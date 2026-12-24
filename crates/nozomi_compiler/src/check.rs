//! The type checker (roadmap M1, first part).
//!
//! OCaml-style inference over a whole module (D87): types flow through
//! each body, callees are checked before callers and a `rec` group
//! together (D211). What a body leaves open is fixed by the module's call
//! sites (D261): a number type, or a value a body only calls methods on.
//! Whatever is still open at the end is `annotation-needed`. Integer
//! literals have no default type (D24).
//!
//! Not yet here: traits and bounds, `.nzi` interfaces, references and
//! lifetimes (`&T` is checked as `T`), sized integer arithmetic limits.

use crate::ast::*;
use nozomi_syntax::parser::parse_type;
use std::collections::{HashMap, HashSet};

// ------------------------------------------------------------- types

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Var(u32),
    Con(String, Vec<Ty>),
    Fn(Vec<FnParam>, Box<Ty>),
    Tuple(Vec<Ty>),
    /// A type parameter inside its generic function: `T` in
    /// `let largest<T: Shape> …`. It equals only itself (rigid).
    Param(u32),
    /// After an error: unifies with anything, so one mistake gives one error.
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FnParam {
    pub label: Option<String>,
    pub ty: Ty,
    pub optional: bool,
}

fn con(name: &str) -> Ty {
    Ty::Con(name.to_string(), vec![])
}
fn unit() -> Ty {
    Ty::Tuple(vec![])
}
fn fn_ty(params: Vec<Ty>, ret: Ty) -> Ty {
    Ty::Fn(params.into_iter().map(|ty| FnParam { label: None, ty, optional: false }).collect(), Box::new(ret))
}

const INTS: &[&str] = &["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "isize"];
const FLOATS: &[&str] = &["f32", "f64"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Any,
    Int,
    Float,
    Num,
}

struct VarInfo {
    link: Option<Ty>,
    kind: Kind,
    /// The span that first gave this variable a type, for "this makes it a
    /// `u64`" notes, and the span that created it.
    fixed_at: Option<Span>,
    born_at: Span,
}

#[derive(Clone, Debug)]
struct Scheme {
    vars: Vec<u32>,
    /// Type parameters, replaced by fresh variables at each use; their
    /// bounds become obligations there.
    params: Vec<u32>,
    ty: Ty,
}

impl Scheme {
    fn mono(ty: Ty) -> Self {
        Scheme { vars: vec![], params: vec![], ty }
    }
}

struct ParamInfo {
    name: String,
    bounds: Vec<String>,
}

struct TraitInfo<'a> {
    vals: Vec<&'a ValDef>,
    bodies: Vec<&'a FnDef>,
}

/// Traits the standard library will define; their impls on built-in types
/// are known to the checker (`builtin_impl`).
const STD_TRAITS: &[&str] = &["Eq", "Ord", "Hash", "Copy", "Clone", "Debug", "Display", "Default", "Iterator", "Drop"];

#[derive(Clone)]
struct Binding {
    scheme: Scheme,
    /// A function defined with `()`: naming it calls it (D310).
    auto_call: bool,
}

// ------------------------------------------------------------- errors

#[derive(Debug, Clone)]
pub struct CheckError {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub label: Option<String>,
    pub notes: Vec<(Span, String)>,
    pub help: Option<String>,
}

// ------------------------------------------------------------- type definitions

struct StructInfo<'a> {
    params: Vec<String>,
    fields: Vec<(String, &'a Type)>,
}

struct VariantSig {
    name: String,
    payload: Vec<Type>,
    record: Option<Vec<String>>,
    from: bool,
}

struct EnumInfo {
    params: Vec<String>,
    variants: Vec<VariantSig>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum NodeId {
    Free(usize),
    Method(usize),
    /// A trait's default method, checked once with `Self` abstract.
    Default(usize),
}

enum Deferred {
    Member { recv: Ty, name: String, result: Ty, span: Span, trusted: bool },
    Index { base: Ty, idx: Ty, result: Ty, span: Span },
    Iter { coll: Ty, elem: Ty, span: Span },
    /// A variant that several enums have: where it is used decides.
    Variant { name: String, ty: Ty, payload: Vec<Ty>, span: Span },
    /// `try` without a label: the error converts into the function's error
    /// type, directly or through a `from` variant (D259).
    Convert { from: Ty, to: Ty, span: Span },
    /// `ty` must implement trait `tr`: from `==`, `<`, `#{x}`, or a bound
    /// on the type parameter `param` of a generic that was called.
    Impl { ty: Ty, tr: String, span: Span, param: Option<u32> },
}

struct MatchRecord<'a> {
    span: Span,
    ty: Ty,
    arms: Vec<(&'a Pat, bool)>,
    what: String,
}

/// Which jumps a `par for` around this code forbids (D100).
#[derive(Clone, Copy, PartialEq)]
enum Jumps {
    Free,
    /// Right in the body: no jump has a meaning.
    InPar,
    /// In a loop inside the body: `break` and `next` leave that loop.
    InInnerLoop,
}

struct RetCtx {
    ret: Ty,
}

/// What the checker learned that the interpreter uses: the integer type of
/// each arithmetic operation, by its span, so a `u8` traps at 256.
#[derive(Debug, Default, Clone)]
pub struct Facts {
    pub int_ops: HashMap<Span, &'static str>,
    /// The enum of each `.Variant`, by its span: two enums can have
    /// variants of the same name.
    pub variants: HashMap<Span, String>,
    /// The type each `m[k].push x` starts an entry with.
    pub map_entries: HashMap<Span, String>,
}

/// Every type the checker found, for the backends (`lower.rs`). Nodes are
/// keyed by address, so the `File` must not move while this is used.
#[derive(Default)]
pub struct Typed<'a> {
    /// The type of each expression.
    pub exprs: HashMap<*const Expr, Ty>,
    /// The type of each function, method and local function; a receiver is
    /// the first parameter.
    pub fns: HashMap<*const FnDef, Ty>,
    pub free_fns: HashMap<String, &'a FnDef>,
    /// Methods by type name, with the trait they implement.
    pub methods: HashMap<String, Vec<(&'a FnDef, Option<String>)>>,
    /// Default methods by trait name.
    pub defaults: HashMap<String, Vec<&'a FnDef>>,
    /// The type parameter that stands for `Self` in each trait.
    pub trait_self: HashMap<String, Ty>,
    /// Type name -> the traits it implements.
    pub impls: HashMap<String, Vec<String>>,
}

pub struct Checker<'a> {
    params: Vec<ParamInfo>,
    traits: HashMap<String, TraitInfo<'a>>,
    /// Type name -> the traits it implements (impls and `deriving`).
    impls: HashMap<String, Vec<String>>,
    /// Top-level `val` lines by function name.
    vals: HashMap<String, &'a ValDef>,
    /// Trait default methods: (trait, def).
    default_defs: Vec<(String, &'a FnDef)>,
    /// Each trait's abstract `Self`.
    trait_self: HashMap<String, Ty>,
    impl_defs: Vec<&'a ImplDef>,
    int_ops: Vec<(Span, Ty)>,
    variant_enums: HashMap<Span, String>,
    int_lits: Vec<(Span, i128, Ty)>,
    vars: Vec<VarInfo>,
    scopes: Vec<HashMap<String, Binding>>,
    structs: HashMap<String, StructInfo<'a>>,
    enums: HashMap<String, EnumInfo>,
    /// Methods by type name: (method name, its node).
    methods: HashMap<String, Vec<(String, NodeId)>>,
    free_fns: Vec<&'a FnDef>,
    /// Methods in impls: (type name, def, the impl's trait).
    method_defs: Vec<(String, &'a FnDef, Option<String>)>,
    /// The impl each of them is in.
    method_impls: Vec<&'a ImplDef>,
    /// The impl's type parameters, as each method sees them.
    impl_params: HashMap<usize, HashMap<String, Ty>>,
    node_ty: HashMap<NodeId, Scheme>,
    checked: HashSet<NodeId>,
    deferred: Vec<Deferred>,
    matches: Vec<MatchRecord<'a>>,
    holes: Vec<(Span, Ty)>,
    ret: Vec<RetCtx>,
    /// How many scopes were open where the `par for` around this code
    /// began: names from those scopes are shared between its threads.
    par_depth: usize,
    /// Inside an `unsafe`.
    trusted: bool,
    interfaces: &'a [Interface],
    /// The type parameters each function's annotations can name.
    fn_generics: HashMap<*const FnDef, HashMap<String, Ty>>,
    /// Those of the functions around the code being checked.
    generics: Vec<HashMap<String, Ty>>,
    /// `m[k].push x`: the type an entry starts as (D267).
    map_entries: Vec<(Span, Ty)>,
    /// How many values the variant about to be checked is given.
    variant_args: usize,
    jumps: Jumps,
    self_ty: Vec<Ty>,
    expr_types: Vec<(*const Expr, Ty)>,
    local_fns: Vec<(*const FnDef, Ty)>,
    pub errors: Vec<CheckError>,
}

/// Check a whole file. Returns every error found, in source order.
pub fn check_file(file: &File) -> Vec<CheckError> {
    check_file_facts(file).0
}

/// Check a whole file; also return the facts the interpreter uses.
pub fn check_file_facts(file: &File) -> (Vec<CheckError>, Facts) {
    let (errors, facts, _) = check_file_typed(file);
    (errors, facts)
}

/// Check a whole file and keep every type, for the backends.
pub fn check_file_typed(file: &File) -> (Vec<CheckError>, Facts, Typed<'_>) {
    let mut c = Checker::new();
    c.check(file);
    let typed = c.typed();
    let mut facts = Facts { variants: std::mem::take(&mut c.variant_enums), ..Facts::default() };
    for (span, t) in std::mem::take(&mut c.int_ops) {
        if let Ty::Con(n, _) = c.resolve(&t) {
            if let Some(name) = INTS.iter().find(|i| **i == n) {
                facts.int_ops.insert(span, *name);
            }
        }
    }
    for (span, t) in std::mem::take(&mut c.map_entries) {
        match c.resolve(&t) {
            Ty::Con(n, _) if matches!(n.as_str(), "Vector" | "Map" | "String") => drop(facts.map_entries.insert(span, n)),
            Ty::Error | Ty::Var(_) => {}
            t => {
                let s = c.show(&t);
                let e = c.error("type-mismatch", &span, format!("a new entry can't start as an empty `{s}`"));
                e.help = Some("put a value in with `m[k] = …` first, or look it up with `m.get k`".into());
            }
        }
    }
    let mut errors = c.errors;
    errors.sort_by_key(|e| e.span.start);
    (errors, facts, typed)
}

/// The range of an integer type, as i128.
pub fn int_range(name: &str) -> (i128, i128) {
    match name {
        "i8" => (i8::MIN as i128, i8::MAX as i128),
        "i16" => (i16::MIN as i128, i16::MAX as i128),
        "i32" => (i32::MIN as i128, i32::MAX as i128),
        "u8" => (0, u8::MAX as i128),
        "u16" => (0, u16::MAX as i128),
        "u32" => (0, u32::MAX as i128),
        "u64" | "usize" => (0, u64::MAX as i128),
        _ => (i64::MIN as i128, i64::MAX as i128),
    }
}

impl<'a> Checker<'a> {
    fn new() -> Self {
        let mut c = Checker {
            params: Vec::new(),
            traits: HashMap::new(),
            impls: HashMap::new(),
            vals: HashMap::new(),
            default_defs: Vec::new(),
            trait_self: HashMap::new(),
            impl_defs: Vec::new(),
            int_ops: Vec::new(),
            variant_enums: HashMap::new(),
            par_depth: 0,
            trusted: false,
            interfaces: &[],
            fn_generics: HashMap::new(),
            generics: Vec::new(),
            map_entries: Vec::new(),
            variant_args: 0,
            jumps: Jumps::Free,
            int_lits: Vec::new(),
            vars: Vec::new(),
            scopes: vec![HashMap::new()],
            structs: HashMap::new(),
            enums: HashMap::new(),
            methods: HashMap::new(),
            free_fns: Vec::new(),
            method_defs: Vec::new(),
            method_impls: Vec::new(),
            impl_params: HashMap::new(),
            node_ty: HashMap::new(),
            checked: HashSet::new(),
            deferred: Vec::new(),
            matches: Vec::new(),
            holes: Vec::new(),
            ret: Vec::new(),
            self_ty: Vec::new(),
            expr_types: Vec::new(),
            local_fns: Vec::new(),
            errors: Vec::new(),
        };
        let t = |s: &str| parse_type(s).unwrap();
        c.enums.insert(
            "Option".into(),
            EnumInfo {
                params: vec!["T".into()],
                variants: vec![
                    VariantSig { name: "Some".into(), payload: vec![t("T")], record: None, from: false },
                    VariantSig { name: "None".into(), payload: vec![], record: None, from: false },
                ],
            },
        );
        c.enums.insert(
            "Result".into(),
            EnumInfo {
                params: vec!["T".into(), "E".into()],
                variants: vec![
                    VariantSig { name: "Ok".into(), payload: vec![t("T")], record: None, from: false },
                    VariantSig { name: "Err".into(), payload: vec![t("E")], record: None, from: false },
                ],
            },
        );
        c
    }

    fn typed(&mut self) -> Typed<'a> {
        // A float nothing fixes is an `f64`, as the interpreter has it.
        for v in &mut self.vars {
            if v.link.is_none() && v.kind == Kind::Float {
                v.link = Some(con("f64"));
            }
        }
        let mut t = Typed { impls: self.impls.clone(), trait_self: self.trait_self.clone(), ..Typed::default() };
        for (e, ty) in std::mem::take(&mut self.expr_types) {
            t.exprs.insert(e, self.zonk(&ty));
        }
        for (f, ty) in std::mem::take(&mut self.local_fns) {
            t.fns.insert(f, self.zonk(&ty));
        }
        for (id, s) in &self.node_ty {
            t.fns.insert(self.node_def(*id), self.zonk(&s.ty));
        }
        for f in &self.free_fns {
            t.free_fns.insert(f.name.clone(), f);
        }
        for (ty, f, tr) in &self.method_defs {
            t.methods.entry(ty.clone()).or_default().push((f, tr.clone()));
        }
        for (tr, f) in &self.default_defs {
            t.defaults.entry(tr.clone()).or_default().push(f);
        }
        t
    }

    fn error(&mut self, code: &'static str, span: &Span, message: impl Into<String>) -> &mut CheckError {
        self.errors.push(CheckError { code, message: message.into(), span: span.clone(), label: None, notes: vec![], help: None });
        self.errors.last_mut().unwrap()
    }

    // ------------------------------------------------------------- variables

    fn fresh(&mut self, kind: Kind, span: &Span) -> Ty {
        self.vars.push(VarInfo { link: None, kind, fixed_at: None, born_at: span.clone() });
        Ty::Var(self.vars.len() as u32 - 1)
    }

    fn resolve(&self, t: &Ty) -> Ty {
        match t {
            Ty::Var(v) => match &self.vars[*v as usize].link {
                Some(l) => self.resolve(l),
                None => t.clone(),
            },
            _ => t.clone(),
        }
    }

    fn zonk(&self, t: &Ty) -> Ty {
        match self.resolve(t) {
            Ty::Con(n, args) => Ty::Con(n, args.iter().map(|a| self.zonk(a)).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|p| FnParam { ty: self.zonk(&p.ty), ..p.clone() }).collect(), Box::new(self.zonk(&r))),
            Ty::Tuple(items) => Ty::Tuple(items.iter().map(|a| self.zonk(a)).collect()),
            other => other,
        }
    }

    fn occurs(&self, v: u32, t: &Ty) -> bool {
        match self.resolve(t) {
            Ty::Var(w) => v == w,
            Ty::Con(_, args) => args.iter().any(|a| self.occurs(v, a)),
            Ty::Fn(ps, r) => ps.iter().any(|p| self.occurs(v, &p.ty)) || self.occurs(v, &r),
            Ty::Tuple(items) => items.iter().any(|a| self.occurs(v, a)),
            Ty::Param(_) | Ty::Error => false,
        }
    }

    fn kind_accepts(kind: Kind, t: &Ty) -> bool {
        match (kind, t) {
            (Kind::Any, _) | (_, Ty::Error) => true,
            (Kind::Int, Ty::Con(n, _)) => INTS.contains(&n.as_str()),
            (Kind::Float, Ty::Con(n, _)) => FLOATS.contains(&n.as_str()),
            (Kind::Num, Ty::Con(n, _)) => INTS.contains(&n.as_str()) || FLOATS.contains(&n.as_str()),
            _ => false,
        }
    }

    fn join_kinds(a: Kind, b: Kind) -> Option<Kind> {
        use Kind::*;
        Some(match (a, b) {
            (Any, k) | (k, Any) => k,
            (Num, k) | (k, Num) => k,
            (Int, Int) => Int,
            (Float, Float) => Float,
            _ => return None,
        })
    }

    /// Unify; on failure return the two clashing types, fully resolved.
    fn unify(&mut self, a: &Ty, b: &Ty, at: &Span) -> Result<(), (Ty, Ty)> {
        let a = self.resolve(a);
        let b = self.resolve(b);
        match (&a, &b) {
            (Ty::Var(x), Ty::Error) | (Ty::Error, Ty::Var(x)) => {
                // A value that meets an error is an error: one mistake,
                // one message.
                self.vars[*x as usize].link = Some(Ty::Error);
                Ok(())
            }
            (Ty::Error, _) | (_, Ty::Error) => Ok(()),
            (Ty::Var(x), Ty::Var(y)) if x == y => Ok(()),
            (Ty::Param(a2), Ty::Param(b2)) if a2 == b2 => Ok(()),
            (Ty::Var(x), Ty::Var(y)) => {
                let (kx, ky) = (self.vars[*x as usize].kind, self.vars[*y as usize].kind);
                let Some(k) = Self::join_kinds(kx, ky) else { return Err((self.zonk(&a), self.zonk(&b))) };
                self.vars[*y as usize].kind = k;
                if self.vars[*y as usize].fixed_at.is_none() {
                    self.vars[*y as usize].fixed_at = self.vars[*x as usize].fixed_at.clone();
                }
                self.vars[*x as usize].link = Some(b.clone());
                Ok(())
            }
            (Ty::Var(x), t) | (t, Ty::Var(x)) => {
                let x = *x;
                if self.occurs(x, t) {
                    return Err((self.zonk(&a), self.zonk(&b)));
                }
                if !Self::kind_accepts(self.vars[x as usize].kind, t) {
                    return Err((self.zonk(&a), self.zonk(&b)));
                }
                self.vars[x as usize].link = Some(t.clone());
                self.vars[x as usize].fixed_at = Some(at.clone());
                Ok(())
            }
            (Ty::Con(n, xs), Ty::Con(m, ys)) => {
                if n != m || xs.len() != ys.len() {
                    return Err((self.zonk(&a), self.zonk(&b)));
                }
                for (x, y) in xs.clone().iter().zip(ys.clone().iter()) {
                    if self.unify(x, y, at).is_err() {
                        return Err((self.zonk(&a), self.zonk(&b)));
                    }
                }
                Ok(())
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => {
                if xs.len() != ys.len() {
                    return Err((self.zonk(&a), self.zonk(&b)));
                }
                for (x, y) in xs.clone().iter().zip(ys.clone().iter()) {
                    if self.unify(x, y, at).is_err() {
                        return Err((self.zonk(&a), self.zonk(&b)));
                    }
                }
                Ok(())
            }
            (Ty::Fn(px, rx), Ty::Fn(py, ry)) => {
                if px.len() != py.len() {
                    return Err((self.zonk(&a), self.zonk(&b)));
                }
                for (x, y) in px.clone().iter().zip(py.clone().iter()) {
                    if self.unify(&x.ty, &y.ty, at).is_err() {
                        return Err((self.zonk(&a), self.zonk(&b)));
                    }
                }
                let (rx, ry) = (rx.clone(), ry.clone());
                self.unify(&rx, &ry, at).map_err(|_| (self.zonk(&a), self.zonk(&b)))
            }
            _ => Err((self.zonk(&a), self.zonk(&b))),
        }
    }

    /// Unify `found` (the type of the code at `span`) with `expected`,
    /// reporting a `type-mismatch` that names the line that fixed the
    /// expected type.
    fn expect(&mut self, expected: &Ty, found: &Ty, span: &Span) {
        let origin = match expected {
            Ty::Var(v) => self.var_origin(*v),
            _ => None,
        };
        if let Err((e, f)) = self.unify(expected, found, span) {
            let (es, fs) = (self.show(&e), self.show(&f));
            let err = self.error("type-mismatch", span, format!("expected `{es}`, found `{fs}`"));
            err.label = Some(format!("this is a `{fs}`"));
            if let Some(o) = origin {
                if o != *span {
                    err.notes.push((o, format!("this makes it a `{es}`")));
                }
            }
        }
    }

    fn var_origin(&self, v: u32) -> Option<Span> {
        let mut v = v;
        loop {
            let info = &self.vars[v as usize];
            if let Some(s) = &info.fixed_at {
                return Some(s.clone());
            }
            match &info.link {
                Some(Ty::Var(w)) => v = *w,
                _ => return None,
            }
        }
    }

    fn require_kind(&mut self, t: &Ty, kind: Kind, span: &Span, what: &str) {
        match self.resolve(t) {
            Ty::Var(v) => match Self::join_kinds(self.vars[v as usize].kind, kind) {
                Some(k) => self.vars[v as usize].kind = k,
                None => {
                    let s = self.show(t);
                    self.error("type-mismatch", span, format!("{what} needs {}, found `{s}`", kind_name(kind)));
                }
            },
            ref r => {
                if !Self::kind_accepts(kind, r) {
                    let s = self.show(r);
                    self.error("type-mismatch", span, format!("{what} needs {}, found `{s}`", kind_name(kind)));
                }
            }
        }
    }

    pub fn show(&self, t: &Ty) -> String {
        match self.resolve(t) {
            Ty::Var(v) => match self.vars[v as usize].kind {
                Kind::Int => "{integer}".into(),
                Kind::Float => "{float}".into(),
                Kind::Num => "{number}".into(),
                Kind::Any => "_".into(),
            },
            Ty::Con(n, args) if n == "Option" && args.len() == 1 => format!("{}?", self.show(&args[0])),
            Ty::Con(n, args) if n == "MutPtr" => format!("*mut {}", self.show(&args[0])),
            Ty::Con(n, args) if n == "ConstPtr" => format!("*const {}", self.show(&args[0])),
            Ty::Con(n, args) if args.is_empty() => n,
            Ty::Con(n, args) => format!("{n}<{}>", args.iter().map(|a| self.show(a)).collect::<Vec<_>>().join(", ")),
            Ty::Tuple(items) if items.is_empty() => "()".into(),
            Ty::Tuple(items) => format!("({})", items.iter().map(|a| self.show(a)).collect::<Vec<_>>().join(", ")),
            Ty::Fn(ps, r) => {
                let mut parts: Vec<String> = ps
                    .iter()
                    .map(|p| {
                        let s = match self.resolve(&p.ty) {
                            Ty::Fn(..) => format!("({})", self.show(&p.ty)),
                            _ => self.show(&p.ty),
                        };
                        match &p.label {
                            Some(l) => format!("~{l}:{s}"),
                            None => s,
                        }
                    })
                    .collect();
                if parts.is_empty() {
                    parts.push("()".into());
                }
                parts.push(self.show(&r));
                parts.join(" -> ")
            }
            Ty::Param(p) => self.params[p as usize].name.clone(),
            Ty::Error => "{error}".into(),
        }
    }

    // ------------------------------------------------------------- schemes

    fn instantiate(&mut self, s: &Scheme, span: &Span) -> Ty {
        if s.vars.is_empty() && s.params.is_empty() {
            return s.ty.clone();
        }
        let mut map = HashMap::new();
        for v in &s.vars {
            let kind = self.vars[*v as usize].kind;
            map.insert(*v, self.fresh(kind, span));
        }
        let mut pmap = HashMap::new();
        for p in &s.params {
            let t = self.fresh(Kind::Any, span);
            for b in self.params[*p as usize].bounds.clone() {
                self.deferred.push(Deferred::Impl { ty: t.clone(), tr: b, span: span.clone(), param: Some(*p) });
            }
            pmap.insert(*p, t);
        }
        let t = self.subst_vars(&s.ty, &map);
        self.subst_params(&t, &pmap)
    }

    fn subst_params(&self, t: &Ty, map: &HashMap<u32, Ty>) -> Ty {
        match self.resolve(t) {
            Ty::Param(p) => map.get(&p).cloned().unwrap_or(Ty::Param(p)),
            Ty::Con(n, args) => Ty::Con(n, args.iter().map(|a| self.subst_params(a, map)).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|p| FnParam { ty: self.subst_params(&p.ty, map), ..p.clone() }).collect(), Box::new(self.subst_params(&r, map))),
            Ty::Tuple(items) => Ty::Tuple(items.iter().map(|a| self.subst_params(a, map)).collect()),
            other => other,
        }
    }

    fn free_params(&self, t: &Ty, out: &mut Vec<u32>) {
        match self.resolve(t) {
            Ty::Param(p) => {
                if !out.contains(&p) {
                    out.push(p)
                }
            }
            Ty::Con(_, args) => args.iter().for_each(|a| self.free_params(a, out)),
            Ty::Fn(ps, r) => {
                ps.iter().for_each(|p| self.free_params(&p.ty, out));
                self.free_params(&r, out);
            }
            Ty::Tuple(items) => items.iter().for_each(|a| self.free_params(a, out)),
            _ => {}
        }
    }

    fn new_param(&mut self, name: &str, bounds: Vec<String>) -> Ty {
        self.params.push(ParamInfo { name: name.to_string(), bounds });
        Ty::Param(self.params.len() as u32 - 1)
    }

    fn subst_vars(&self, t: &Ty, map: &HashMap<u32, Ty>) -> Ty {
        match self.resolve(t) {
            Ty::Var(v) => map.get(&v).cloned().unwrap_or(Ty::Var(v)),
            Ty::Con(n, args) => Ty::Con(n, args.iter().map(|a| self.subst_vars(a, map)).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|p| FnParam { ty: self.subst_vars(&p.ty, map), ..p.clone() }).collect(), Box::new(self.subst_vars(&r, map))),
            Ty::Tuple(items) => Ty::Tuple(items.iter().map(|a| self.subst_vars(a, map)).collect()),
            other => other,
        }
    }

    fn free_vars(&self, t: &Ty, out: &mut Vec<u32>) {
        match self.resolve(t) {
            Ty::Var(v) => {
                if !out.contains(&v) {
                    out.push(v)
                }
            }
            Ty::Con(_, args) => args.iter().for_each(|a| self.free_vars(a, out)),
            Ty::Fn(ps, r) => {
                ps.iter().for_each(|p| self.free_vars(&p.ty, out));
                self.free_vars(&r, out);
            }
            Ty::Tuple(items) => items.iter().for_each(|a| self.free_vars(a, out)),
            Ty::Param(_) | Ty::Error => {}
        }
    }

    /// Generalise what the body left open (D211): plain type variables
    /// become type parameters. Number types and values still waiting on a
    /// method call stay open, for the module's call sites to fix (D261).
    fn generalize(&self, t: &Ty) -> Scheme {
        let mut fv = Vec::new();
        self.free_vars(t, &mut fv);
        let mut locked = Vec::new();
        for d in &self.deferred {
            match d {
                Deferred::Member { recv, result, .. } => {
                    self.free_vars(recv, &mut locked);
                    self.free_vars(result, &mut locked);
                }
                Deferred::Index { base, idx, result, .. } => {
                    self.free_vars(base, &mut locked);
                    self.free_vars(idx, &mut locked);
                    self.free_vars(result, &mut locked);
                }
                Deferred::Iter { coll, elem, .. } => {
                    self.free_vars(coll, &mut locked);
                    self.free_vars(elem, &mut locked);
                }
                Deferred::Convert { from, to, .. } => {
                    self.free_vars(from, &mut locked);
                    self.free_vars(to, &mut locked);
                }
                Deferred::Impl { ty, .. } => self.free_vars(ty, &mut locked),
                Deferred::Variant { ty, payload, .. } => {
                    self.free_vars(ty, &mut locked);
                    payload.iter().for_each(|t| self.free_vars(t, &mut locked));
                }
            }
        }
        let vars = fv.into_iter().filter(|v| self.vars[*v as usize].kind == Kind::Any && !locked.contains(v)).collect();
        let mut params = Vec::new();
        self.free_params(t, &mut params);
        Scheme { vars, params, ty: t.clone() }
    }

    // ------------------------------------------------------------- AST types

    fn conv_type(&mut self, t: &Type, params: &HashMap<String, Ty>, span: &Span) -> Ty {
        match t {
            Type::Path { segments, args } => {
                let name = segments.join(".");
                if let Some(p) = params.get(&name).or_else(|| self.generics.iter().rev().find_map(|g| g.get(&name))) {
                    return p.clone();
                }
                let args: Vec<Ty> = args.iter().map(|a| self.conv_type(a, params, span)).collect();
                match name.as_str() {
                    "Self" => self.self_ty.last().cloned().unwrap_or(Ty::Error),
                    "str" | "String" => con("String"),
                    // A box is transparent to the checker: `.Add (.Num 1) …`.
                    "Box" | "Rc" | "Arc" if args.len() == 1 => args[0].clone(),
                    "Vec" | "List" => Ty::Con("Vector".into(), args),
                    _ => {
                        let n = if let Some(e) = self.enums.get(&name) {
                            e.params.len()
                        } else if let Some(s) = self.structs.get(&name) {
                            s.params.len()
                        } else {
                            args.len()
                        };
                        let mut args = args;
                        while args.len() < n {
                            args.push(self.fresh(Kind::Any, span));
                        }
                        Ty::Con(name, args)
                    }
                }
            }
            Type::Ref { inner, .. } => self.conv_type(inner, params, span),
            Type::Ptr { mutable, inner } => Ty::Con(if *mutable { "MutPtr" } else { "ConstPtr" }.into(), vec![self.conv_type(inner, params, span)]),
            Type::Tuple(items) => Ty::Tuple(items.iter().map(|a| self.conv_type(a, params, span)).collect()),
            Type::Array { elem, .. } | Type::Slice(elem) => Ty::Con("Vector".into(), vec![self.conv_type(elem, params, span)]),
            Type::Option(inner) => Ty::Con("Option".into(), vec![self.conv_type(inner, params, span)]),
            Type::Fn { params: ps, ret } => {
                let ps: Vec<Ty> = ps.iter().map(|p| self.conv_type(p, params, span)).collect();
                let r = self.conv_type(ret, params, span);
                fn_ty(ps, r)
            }
            Type::Infer => self.fresh(Kind::Any, span),
        }
    }

    /// A built-in signature, with each single capital letter a fresh type
    /// variable: `Vector<T> -> (T -> U) -> Vector<U>`.
    fn sig(&mut self, s: &str, span: &Span) -> Ty {
        let t = parse_type(s).unwrap_or_else(|e| panic!("bad built-in signature {s:?}: {e:?}"));
        let mut params = HashMap::new();
        collect_letters(&t, &mut |l| {
            params.entry(l.to_string()).or_insert(());
        });
        let mut map = HashMap::new();
        for l in params.keys() {
            let kind = if l == "N" { Kind::Num } else { Kind::Any };
            map.insert(l.clone(), self.fresh(kind, span));
        }
        self.conv_type(&t, &map, span)
    }

    // ------------------------------------------------------------- module

    fn check(&mut self, file: &'a File) {
        self.interfaces = &file.interfaces;
        self.collect(&file.items);
        // Constants first: functions may read them.
        for item in &file.items {
            if let Stmt::Const { name, ty, value, span } = item {
                let vt = self.infer(value);
                if let Some(t) = ty {
                    let at = self.conv_type(t, &HashMap::new(), span);
                    self.expect(&at, &vt, &value.span);
                }
                self.scopes[0].insert(name.clone(), Binding { scheme: Scheme::mono(vt), auto_call: false });
            }
        }
        // Function nodes: free functions and methods, callees first (D211).
        let mut nodes: Vec<NodeId> = (0..self.free_fns.len()).map(NodeId::Free).collect();
        nodes.extend((0..self.method_defs.len()).map(NodeId::Method));
        nodes.extend((0..self.default_defs.len()).map(NodeId::Default));
        for &n in &nodes {
            let def = self.node_def(n);
            let st = self.node_self_ty(n, &def.span);
            self.self_ty.push(st.clone());
            let outer = if let NodeId::Method(i) = n { self.impl_params(i) } else { HashMap::new() };
            let t = self.def_mono_type(def, outer);
            // A `val` line fixes the type: a top-level one for a
            // function, the trait's for a method of a trait impl or a
            // default method.
            let val = match n {
                NodeId::Free(_) => self.vals.get(&def.name).copied(),
                NodeId::Method(i) => self.method_defs[i].2.as_ref().and_then(|tr| self.trait_val(tr, &def.name)),
                NodeId::Default(i) => self.trait_val(&self.default_defs[i].0.clone(), &def.name),
            };
            if let Some(v) = val {
                let vt = self.val_type(v, Some(st));
                self.agree_with_val(&vt, &t, v, def);
            }
            self.self_ty.pop();
            self.node_ty.insert(n, Scheme::mono(t));
        }
        self.check_impls();
        for n in 0..self.free_fns.len() {
            let def = self.free_fns[n];
            self.scopes[0].insert(def.name.clone(), Binding { scheme: Scheme::mono(Ty::Error), auto_call: def.unit_param && def.params.is_empty() });
        }
        for group in self.sccs(&nodes) {
            for &n in &group {
                self.check_node(n);
            }
            self.solve(false);
            for &n in &group {
                let t = self.node_ty[&n].ty.clone();
                let s = self.generalize(&t);
                self.node_ty.insert(n, s);
                self.checked.insert(n);
            }
        }
        // Top-level statements, in order.
        for item in &file.items {
            match item {
                Stmt::Fns { .. } | Stmt::Struct(_) | Stmt::Enum(_) | Stmt::Impl(_) | Stmt::Trait(_) | Stmt::Decl { .. } | Stmt::Mod { .. } | Stmt::Use { .. } | Stmt::Val(_) | Stmt::Const { .. } => {}
                other => {
                    self.ret.push(RetCtx { ret: Ty::Error });
                    self.stmt(other);
                    self.ret.pop();
                }
            }
        }
        self.solve(true);
        self.finish();
    }

    fn collect(&mut self, items: &'a [Stmt]) {
        for item in items {
            match item {
                Stmt::Struct(s) => {
                    self.structs.insert(s.name.clone(), StructInfo { params: s.generics.clone(), fields: s.fields.iter().map(|(n, t)| (n.clone(), t)).collect() });
                }
                Stmt::Enum(e) => {
                    let variants = e
                        .variants
                        .iter()
                        .map(|v| VariantSig {
                            name: v.name.clone(),
                            payload: match &v.payload {
                                VariantPayload::None => vec![],
                                VariantPayload::Tuple(t) => t.clone(),
                                VariantPayload::Record(r) => r.iter().map(|f| f.1.clone()).collect(),
                            },
                            record: match &v.payload {
                                VariantPayload::Record(r) => Some(r.iter().map(|f| f.0.clone()).collect()),
                                _ => None,
                            },
                            from: v.from,
                        })
                        .collect();
                    self.enums.insert(e.name.clone(), EnumInfo { params: e.generics.clone(), variants });
                    self.impls.entry(e.name.clone()).or_default().extend(e.deriving.iter().cloned());
                }
                Stmt::Trait(t) => {
                    let mut info = TraitInfo { vals: Vec::new(), bodies: Vec::new() };
                    for it in &t.items {
                        match it {
                            Stmt::Val(v) => info.vals.push(v),
                            Stmt::Fns { fns, .. } => info.bodies.extend(fns.iter()),
                            _ => {}
                        }
                    }
                    for f in &info.bodies {
                        self.default_defs.push((t.name.clone(), f));
                    }
                    self.traits.insert(t.name.clone(), info);
                    let st = self.new_param("Self", vec![t.name.clone()]);
                    self.trait_self.insert(t.name.clone(), st);
                }
                Stmt::Val(v) => {
                    self.vals.insert(v.name.clone(), v);
                }
                _ => {}
            }
            if let Stmt::Struct(s) = item {
                self.impls.entry(s.name.clone()).or_default().extend(s.deriving.iter().cloned());
            }
        }
        for item in items {
            match item {
                Stmt::Fns { fns, .. } => self.free_fns.extend(fns.iter()),
                Stmt::Impl(imp) => {
                    let Some(tname) = crate::eval::type_last_name(&imp.ty) else { continue };
                    let tr = imp.trait_name.as_ref().and_then(crate::eval::type_last_name);
                    if let Some(t) = &tr {
                        self.impls.entry(builtin_alias(&tname)).or_default().push(t.clone());
                    }
                    self.impl_defs.push(imp);
                    for it in &imp.items {
                        if let Stmt::Fns { fns, .. } = it {
                            for f in fns {
                                let id = NodeId::Method(self.method_defs.len());
                                self.method_defs.push((tname.clone(), f, tr.clone()));
                                self.method_impls.push(imp);
                                self.methods.entry(tname.clone()).or_default().push((f.name.clone(), id));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn trait_val(&self, tr: &str, name: &str) -> Option<&'a ValDef> {
        self.traits.get(tr)?.vals.iter().find(|v| v.name == name).copied()
    }

    /// The type a `val` line gives, with `Self` as `self_ty`. Its own type
    /// parameters are rigid here; `val_member` instantiates them.
    fn val_type(&mut self, v: &'a ValDef, self_ty: Option<Ty>) -> Ty {
        let mut map = HashMap::new();
        for b in &v.bounds {
            let p = self.new_param(&b.param, b.traits.clone());
            map.insert(b.param.clone(), p);
        }
        if let Some(st) = &self_ty {
            self.self_ty.push(st.clone());
        }
        let mut params = Vec::new();
        if v.receiver.is_some() {
            params.push(FnParam { label: None, ty: self_ty.clone().unwrap_or(Ty::Error), optional: false });
        }
        for vp in &v.params {
            let ty = self.conv_type(&vp.ty, &map, &v.span);
            params.push(FnParam { label: vp.label.clone(), ty, optional: vp.default.is_some() });
        }
        // `val now : () -> Instant` takes `()`: no parameter.
        if params.len() == 1 && v.receiver.is_none() && matches!(params[0].ty, Ty::Tuple(ref t) if t.is_empty()) {
            params.clear();
        }
        let ret = self.conv_type(&v.ret, &map, &v.span);
        if self_ty.is_some() {
            self.self_ty.pop();
        }
        Ty::Fn(params, Box::new(ret))
    }

    fn agree_with_val(&mut self, vt: &Ty, t: &Ty, v: &'a ValDef, def: &'a FnDef) {
        let (Ty::Fn(vp, _), Ty::Fn(dp, _)) = (vt, t) else { return };
        if vp.len() != dp.len() {
            let e = self.error("type-mismatch", &def.span, format!("`{}` takes {} parameter(s), but its `val` line lists {}", def.name, dp.len(), vp.len()));
            e.notes.push((v.span.clone(), "the `val` line".into()));
            return;
        }
        if let Err((a, b)) = self.unify(vt, t, &v.span) {
            let (sa, sb) = (self.show(&a), self.show(&b));
            let e = self.error("type-mismatch", &def.span, format!("`{}` doesn't match its `val` line", def.name));
            e.label = Some(format!("this is `{sb}`"));
            e.notes.push((v.span.clone(), format!("this says `{sa}`")));
        }
    }

    /// A method found through a trait's `val` line, on a receiver of type
    /// `recv`.
    fn val_member(&mut self, v: &'a ValDef, recv: &Ty, span: &Span) -> Ty {
        let before = self.params.len() as u32;
        let t = self.val_type(v, Some(recv.clone()));
        let own: Vec<u32> = (before..self.params.len() as u32).collect();
        let t = self.instantiate(&Scheme { vars: vec![], params: own, ty: t }, span);
        let Ty::Fn(params, ret) = t else { return Ty::Error };
        if v.receiver.is_none() {
            self.error("type-mismatch", span, format!("`{}` has no `self`: call it on the type", v.name));
            return Ty::Error;
        }
        let rest: Vec<FnParam> = params[1..].to_vec();
        if rest.is_empty() {
            return *ret;
        }
        Ty::Fn(rest, ret)
    }

    /// Each `impl Trait for Type` provides what the trait requires, and
    /// nothing it doesn't list.
    fn check_impls(&mut self) {
        for imp in self.impl_defs.clone() {
            let Some(tr) = imp.trait_name.as_ref().and_then(crate::eval::type_last_name) else { continue };
            let provided: Vec<&FnDef> = imp.items.iter().filter_map(|i| if let Stmt::Fns { fns, .. } = i { Some(fns.iter()) } else { None }).flatten().collect();
            let Some(info) = self.traits.get(&tr) else {
                if !STD_TRAITS.contains(&tr.as_str()) {
                    self.error("unknown-name", &imp.span, format!("no trait named `{tr}`"));
                }
                continue;
            };
            let required: Vec<String> = info.vals.iter().filter(|v| !v.default && !info.bodies.iter().any(|b| b.name == v.name)).map(|v| v.name.clone()).collect();
            let listed: Vec<String> = info.vals.iter().map(|v| v.name.clone()).chain(info.bodies.iter().map(|b| b.name.clone())).collect();
            let tname = crate::eval::type_last_name(&imp.ty).unwrap_or_default();
            for m in required {
                if !provided.iter().any(|f| f.name == m) {
                    let e = self.error("missing-method", &imp.span, format!("`impl {tr} for {tname}` is missing `{m}`"));
                    e.help = Some(format!("`{tr}` requires `{m}`; add `let {m} …` to the impl"));
                }
            }
            for f in provided {
                if !listed.contains(&f.name) {
                    self.error("unknown-name", &f.span, format!("`{}` isn't a method of `{tr}`", f.name));
                }
            }
        }
    }

    /// Whether `ty` implements trait `tr`: None while the type is unknown.
    fn implements(&self, ty: &Ty, tr: &str) -> Option<bool> {
        // `<` on its own: an order, maybe partial. Floats have one (only
        // `==` is missing, D92); `sort` and `max` need `Ord`, which they don't.
        if tr == "Compare" {
            let is_float = matches!(self.resolve(ty), Ty::Con(ref n, _) if FLOATS.contains(&n.as_str()))
                || matches!(self.resolve(ty), Ty::Var(v) if matches!(self.vars[v as usize].kind, Kind::Float | Kind::Num));
            return if is_float { Some(true) } else { self.implements(ty, "Ord") };
        }
        let all = |c: &Self, args: &[Ty]| -> Option<bool> {
            let mut unknown = false;
            for a in args {
                match c.implements(a, tr) {
                    Some(false) => return Some(false),
                    None => unknown = true,
                    Some(true) => {}
                }
            }
            if unknown { None } else { Some(true) }
        };
        let int_traits = ["Eq", "Ord", "Hash", "Copy", "Clone", "Debug", "Display", "Default"];
        let float_traits = ["Copy", "Clone", "Debug", "Display", "Default"];
        if tr == ATOMIC {
            return match self.resolve(ty) {
                Ty::Error => Some(true),
                Ty::Var(v) => match self.vars[v as usize].kind {
                    Kind::Int => Some(true),
                    Kind::Float => Some(false),
                    _ => None,
                },
                Ty::Con(n, _) => Some(n == "bool" || INTS.contains(&n.as_str())),
                _ => Some(false),
            };
        }
        match self.resolve(ty) {
            Ty::Error => Some(true),
            Ty::Var(v) => match self.vars[v as usize].kind {
                Kind::Int => Some(int_traits.contains(&tr)),
                Kind::Float => Some(float_traits.contains(&tr)),
                Kind::Num if float_traits.contains(&tr) => Some(true),
                _ => None,
            },
            Ty::Param(p) => Some(tr == "Debug" || self.params[p as usize].bounds.iter().any(|b| b == tr)),
            Ty::Fn(..) => Some(matches!(tr, "Debug" | "Clone" | "Copy")),
            Ty::Tuple(items) => {
                if tr == "Display" {
                    Some(items.is_empty())
                } else {
                    all(self, &items)
                }
            }
            Ty::Con(n, args) => {
                let n = n.as_str();
                if INTS.contains(&n) || n == "bool" || n == "char" {
                    Some(int_traits.contains(&tr))
                } else if FLOATS.contains(&n) {
                    Some(float_traits.contains(&tr))
                } else if n == "String" {
                    Some(tr != "Copy")
                } else if matches!(n, "Vector" | "Map" | "Option" | "Result" | "Range") {
                    match tr {
                        "Display" => Some(false),
                        "Copy" if matches!(n, "Vector" | "Map") => Some(false),
                        "Ord" | "Hash" if n == "Map" => Some(false),
                        _ => all(self, &args),
                    }
                } else if n == "Atomic" {
                    Some(tr == "Debug")
                } else if self.structs.contains_key(n) || self.enums.contains_key(n) {
                    let has = |t: &str| self.impls.get(n).is_some_and(|v| v.iter().any(|x| x == t));
                    Some(tr == "Debug" || has(tr) || (tr == "Clone" && has("Copy")))
                } else {
                    // A type the checker doesn't know yet (`Io.Error`).
                    Some(true)
                }
            }
        }
    }

    fn impl_error(&mut self, ty: &Ty, tr: &str, span: &Span, param: Option<u32>) {
        let t = self.show(ty);
        if tr == ATOMIC {
            let e = self.error("atomic-type", span, format!("an `Atomic` can't hold a `{t}`"));
            e.help = Some("it holds an integer or a `bool`, which the processor can change in one step (D343)".into());
            return;
        }
        let rt = self.resolve(ty);
        let user = match &rt {
            Ty::Con(n, _) if self.structs.contains_key(n) => Some(("struct", n.clone())),
            Ty::Con(n, _) if self.enums.contains_key(n) => Some(("enum", n.clone())),
            _ => None,
        };
        let is_float = matches!(&rt, Ty::Con(n, _) if FLOATS.contains(&n.as_str())) || matches!(&rt, Ty::Var(v) if self.vars[*v as usize].kind == Kind::Float);
        let is_param = matches!(rt, Ty::Param(_));
        if let Some(p) = param {
            let pname = self.params[p as usize].name.clone();
            let e = self.error("missing-impl", span, format!("`{t}` doesn't implement `{tr}`, which this call needs (`{pname}: {tr}`)"));
            if let Some((_, n)) = user {
                e.help = Some(format!("add `impl {tr} for {n}`"));
            }
            return;
        }
        let (message, help) = match tr {
            "Eq" if is_float => ("floats have no `==`".to_string(), Some("use `.ieee_eq` or compare with a tolerance (D92)".to_string())),
            "Eq" => (format!("`{t}` has no `==`"), None),
            "Compare" => (format!("`{t}` can't be compared with `<`"), None),
            "Ord" if is_float => (format!("`{t}` has no total order"), Some("floats have no `Ord`: sort with `.sort_by` and `.total_cmp`".to_string())),
            "Ord" => (format!("`{t}` has no order"), None),
            "Display" => (
                format!("`{t}` has no `Display`, so `#{{…}}` can't show it"),
                Some(match &user {
                    Some((_, n)) => format!("implement it, `impl Display for {n}` with `let fmt &self = …`, or ask for debug output: `#{{…:?}}`"),
                    None => "ask for debug output: `#{…:?}`".to_string(),
                }),
            ),
            _ => (format!("`{t}` doesn't implement `{tr}`"), None),
        };
        let tr = if tr == "Compare" { "Ord" } else { tr };
        let help = help.or_else(|| match (&user, is_param) {
            (Some((kind, n)), _) => Some(format!("derive it: `{kind} {n} deriving {tr}`")),
            (None, true) => Some(format!("add the bound to the type parameter: `<{t}: {tr}>`")),
            _ => None,
        });
        let e = self.error("missing-impl", span, message);
        e.help = help;
    }

    fn need(&mut self, ty: &Ty, tr: &str, span: &Span) {
        self.deferred.push(Deferred::Impl { ty: ty.clone(), tr: tr.to_string(), span: span.clone(), param: None });
    }

    fn node_def(&self, n: NodeId) -> &'a FnDef {
        match n {
            NodeId::Free(i) => self.free_fns[i],
            NodeId::Method(i) => self.method_defs[i].1,
            NodeId::Default(i) => self.default_defs[i].1,
        }
    }

    fn node_self_ty(&mut self, n: NodeId, span: &Span) -> Ty {
        match n {
            NodeId::Free(_) => Ty::Error,
            NodeId::Default(i) => self.trait_self[&self.default_defs[i].0].clone(),
            NodeId::Method(i) => {
                let tname = self.method_defs[i].0.clone();
                let nparams = self.structs.get(&tname).map(|s| s.params.len()).or_else(|| self.enums.get(&tname).map(|e| e.params.len())).unwrap_or(match tname.as_str() {
                    "Vector" | "Option" => 1,
                    "Map" | "Result" => 2,
                    _ => 0,
                });
                let names = self.impl_params(i);
                let imp = self.method_impls[i];
                let written: &[Type] = if let Type::Path { args, .. } = &imp.ty { args } else { &[] };
                let mut args: Vec<Ty> = written.iter().map(|t| self.conv_type(t, &names, span)).collect();
                args.truncate(nparams);
                while args.len() < nparams {
                    args.push(self.fresh(Kind::Any, span));
                }
                Ty::Con(builtin_alias(&tname), args)
            }
        }
    }

    /// `impl<T: Eq> Set<T>`: the parameters are rigid in the methods, which
    /// know only what the bounds say.
    fn impl_params(&mut self, method: usize) -> HashMap<String, Ty> {
        if let Some(m) = self.impl_params.get(&method) {
            return m.clone();
        }
        let imp = self.method_impls[method];
        let mut map = HashMap::new();
        for b in &imp.bounds {
            let p = self.new_param(&b.param, b.traits.clone());
            map.insert(b.param.clone(), p);
        }
        let mut letters = Vec::new();
        collect_letters(&imp.ty, &mut |l| letters.push(l.to_string()));
        for l in letters {
            if !map.contains_key(&l) {
                let t = self.new_param(&l, Vec::new());
                map.insert(l, t);
            }
        }
        self.impl_params.insert(method, map.clone());
        map
    }

    /// A function's type before its body is read: annotations where they
    /// are written, fresh variables elsewhere. A receiver is the first
    /// parameter.
    fn def_mono_type(&mut self, def: &'a FnDef, outer: HashMap<String, Ty>) -> Ty {
        let mut generics = outer;
        for g in &def.generics {
            let bounds = def.bounds.iter().find(|b| &b.param == g).map(|b| b.traits.clone()).unwrap_or_default();
            let p = self.new_param(g, bounds);
            generics.insert(g.clone(), p);
        }
        let mut params = Vec::new();
        if def.receiver.is_some() {
            let s = self.self_ty.last().cloned().unwrap_or(Ty::Error);
            params.push(FnParam { label: None, ty: s, optional: false });
        }
        for p in &def.params {
            let ty = match &p.ty {
                Some(t) => self.conv_type(t, &generics, &p.pat.span),
                None => self.fresh(Kind::Any, &p.pat.span),
            };
            params.push(FnParam { label: p.label.clone(), ty, optional: p.default.is_some() });
        }
        let ret = match &def.ret {
            Some(t) => self.conv_type(t, &generics, &def.span),
            None => self.fresh(Kind::Any, &def.span),
        };
        self.fn_generics.insert(def, generics);
        Ty::Fn(params, Box::new(ret))
    }

    fn check_node(&mut self, n: NodeId) {
        let def = self.node_def(n);
        let Ty::Fn(params, ret) = self.node_ty[&n].ty.clone() else { return };
        let self_ty = match (&n, def.receiver.is_some()) {
            (NodeId::Method(_) | NodeId::Default(_), true) => params[0].ty.clone(),
            (NodeId::Default(i), false) => self.trait_self[&self.default_defs[*i].0].clone(),
            (NodeId::Method(i), false) => {
                let s = def.span.clone();
                self.node_self_ty(NodeId::Method(*i), &s)
            }
            _ => Ty::Error,
        };
        self.self_ty.push(self_ty);
        self.check_fn_body(def, &params, &ret);
        self.self_ty.pop();
    }

    fn check_fn_body(&mut self, def: &'a FnDef, params: &[FnParam], ret: &Ty) {
        self.scopes.push(HashMap::new());
        let jumps = std::mem::replace(&mut self.jumps, Jumps::Free);
        self.generics.push(self.fn_generics.get(&(def as *const _)).cloned().unwrap_or_default());
        let mut i = 0;
        if def.receiver.is_some() {
            let t = params[0].ty.clone();
            self.bind("self", t);
            i = 1;
        }
        for (p, fp) in def.params.iter().zip(params[i..].iter()) {
            if let Some(d) = &p.default {
                let dt = self.infer(d);
                self.expect(&fp.ty, &dt, &d.span);
            }
            let mut binds = Vec::new();
            self.pat(&p.pat, &fp.ty, &mut binds);
            for (n, t) in binds {
                self.bind(&n, t);
            }
        }
        let fallible = crate::eval::fn_is_fallible(def);
        self.ret.push(RetCtx { ret: ret.clone() });
        let body = self.infer(&def.body);
        // D318: a fallible body that ends in a statement ends with `Ok ()`.
        if fallible && matches!(self.resolve(&body), Ty::Tuple(ref t) if t.is_empty()) {
            let e = self.fresh(Kind::Any, &def.span);
            let r = Ty::Con("Result".into(), vec![unit(), e]);
            self.expect(ret, &r, &def.body.span);
        } else {
            let span = last_expr_span(&def.body);
            self.expect(ret, &body, &span);
        }
        self.jumps = jumps;
        self.generics.pop();
        self.ret.pop();
        self.scopes.pop();
    }

    // ------------------------------------------------------------- `par for`

    /// The name a place starts at, if threads share it.
    fn shared_root<'e>(&self, mut e: &'e Expr) -> Option<&'e str> {
        loop {
            match &e.kind {
                ExprKind::Field(b, _) | ExprKind::Index(b, _) | ExprKind::Unary(UnOp::Deref, b) => e = b,
                ExprKind::Name(n) => {
                    let depth = self.scopes.iter().rposition(|s| s.contains_key(n))?;
                    return (0 < depth && depth < self.par_depth).then_some(n);
                }
                _ => return None,
            }
        }
    }
    fn check_race(&mut self, place: &Expr, span: &Span) {
        let Some(name) = self.shared_root(place).map(str::to_string) else { return };
        let e = self.error("data-race", span, format!("`{name}` is shared by every thread of this `par for`, so it can't be changed here"));
        e.help = Some(RACE_HELP.into());
    }
    fn check_jump(&mut self, what: &str, span: &Span) {
        let forbidden = match self.jumps {
            Jumps::Free => false,
            Jumps::InPar => true,
            Jumps::InInnerLoop => !matches!(what, "break" | "next"),
        };
        if forbidden {
            let e = self.error("jump-in-par-for", span, format!("`{what}` can't leave a `par for`: its items run at the same time"));
            e.help = Some(if what == "next" { "put the rest of the body in an `if`".into() } else { "use a plain `for`, or keep the result in an `Atomic`".into() });
        }
    }
    /// A type that is already known.
    fn known(&self, e: &Expr) -> Option<Ty> {
        let (_, t) = self.expr_types.iter().rev().find(|(p, _)| std::ptr::eq(*p, e))?;
        Some(self.resolve(t))
    }
    /// Does this method change its receiver?
    fn changes(&self, t: &Ty, name: &str) -> bool {
        let Ty::Con(n, _) = t else { return false };
        if let Some((_, id)) = self.methods.get(n).and_then(|ms| ms.iter().find(|(m, _)| m == name)) {
            return matches!(self.node_def(*id).receiver, Some(crate::ast::Receiver::RefMut));
        }
        match n.as_str() {
            "Vector" => matches!(name, "push" | "pop" | "insert" | "remove" | "reverse" | "sort" | "sort_by" | "extend"),
            "Map" => matches!(name, "insert" | "remove"),
            "String" => matches!(name, "push" | "push_str"),
            _ => false,
        }
    }
    /// `counter.fetch_add 1 .Relaxed`: note the integer type, so it traps
    /// at its limit, and check that the ordering fits.
    fn atomic_call(&mut self, f: &Expr, args: &[crate::ast::Arg], span: &Span) {
        let ExprKind::Field(recv, op) = &f.kind else { return };
        let Some(Ty::Con(n, of)) = self.known(recv) else { return };
        if n != "Atomic" {
            return;
        }
        if matches!(op.as_str(), "fetch_add" | "fetch_sub") {
            self.int_ops.push((span.clone(), of[0].clone()));
        }
        let Some(last) = args.last() else { return };
        let ExprKind::Variant(order) = &last.value.kind else {
            if matches!(self.known(&last.value), Some(Ty::Con(n, _)) if n == "Ordering") {
                self.error("atomic-ordering", &last.value.span, "write the memory ordering here, as in `.Relaxed`");
            }
            return;
        };
        let fits = match op.as_str() {
            "load" => !matches!(order.as_str(), "Release" | "AcqRel"),
            "store" => !matches!(order.as_str(), "Acquire" | "AcqRel"),
            _ => true,
        };
        if !fits {
            let e = self.error("atomic-ordering", &last.value.span, format!("a `{op}` can't be `.{order}`"));
            e.help = Some(if op == "load" { "use `.Relaxed`, `.Acquire` or `.SeqCst`".into() } else { "use `.Relaxed`, `.Release` or `.SeqCst`".into() });
        }
    }

    fn bind(&mut self, name: &str, t: Ty) {
        self.scopes.last_mut().unwrap().insert(name.to_string(), Binding { scheme: Scheme::mono(t), auto_call: false });
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for s in self.scopes.iter().rev() {
            if let Some(b) = s.get(name) {
                return Some(b.clone());
            }
        }
        None
    }

    /// Strongly connected components of the call graph, callees first.
    fn sccs(&self, nodes: &[NodeId]) -> Vec<Vec<NodeId>> {
        let index_of: HashMap<NodeId, usize> = nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let free_by_name: HashMap<&str, NodeId> = self.free_fns.iter().enumerate().map(|(i, f)| (f.name.as_str(), NodeId::Free(i))).collect();
        let mut methods_by_name: HashMap<&str, Vec<NodeId>> = HashMap::new();
        for (i, (_, f, _)) in self.method_defs.iter().enumerate() {
            methods_by_name.entry(f.name.as_str()).or_default().push(NodeId::Method(i));
        }
        let edges: Vec<Vec<usize>> = nodes
            .iter()
            .map(|n| {
                let mut names = Vec::new();
                let mut members = Vec::new();
                refs_expr(&self.node_def(*n).body, &mut names, &mut members);
                let mut out = Vec::new();
                for nm in names {
                    if let Some(t) = free_by_name.get(nm.as_str()) {
                        out.push(index_of[t]);
                    }
                }
                for m in members {
                    if let Some(ts) = methods_by_name.get(m.as_str()) {
                        out.extend(ts.iter().map(|t| index_of[t]));
                    }
                }
                out
            })
            .collect();
        tarjan(nodes.len(), &edges).into_iter().map(|g| g.into_iter().map(|i| nodes[i]).collect()).collect()
    }

    fn node_scheme_ty(&mut self, n: NodeId, span: &Span) -> Ty {
        let s = self.node_ty[&n].clone();
        if self.checked.contains(&n) {
            return self.instantiate(&s, span);
        }
        // With every type written there is nothing to work out first, so a
        // call may pick its own type arguments, as after the check.
        let def = self.node_def(n);
        if def.ret.is_some() && def.params.iter().all(|p| p.ty.is_some()) {
            let s = self.generalize(&s.ty);
            return self.instantiate(&s, span);
        }
        s.ty
    }

    // ------------------------------------------------------------- deferred

    fn solve(&mut self, final_pass: bool) {
        loop {
            let mut progress = false;
            let pending = std::mem::take(&mut self.deferred);
            for d in pending {
                match self.try_deferred(d) {
                    None => progress = true,
                    Some(d) => self.deferred.push(d),
                }
            }
            if !progress {
                break;
            }
        }
        if !final_pass {
            return;
        }
        // Converts with an open target: the function's error type is the
        // error it passes on.
        let pending = std::mem::take(&mut self.deferred);
        let mut rest = Vec::new();
        for d in pending {
            if let Deferred::Convert { from, to, span } = &d {
                if matches!(self.resolve(to), Ty::Var(_)) {
                    let (f, t, s) = (from.clone(), to.clone(), span.clone());
                    self.expect(&t, &f, &s);
                    continue;
                }
            }
            rest.push(d);
        }
        self.deferred = rest;
        self.solve(false);
        for d in std::mem::take(&mut self.deferred) {
            match d {
                Deferred::Member { name, span, .. } => {
                    let e = self.error("annotation-needed", &span, format!("the type of this value isn't known here, so `.{name}` can't be looked up"));
                    e.label = Some("a method call or a field needs the receiver's type".into());
                    e.help = Some("annotate the binding or parameter this value comes from".into());
                }
                Deferred::Index { span, .. } => {
                    self.error("annotation-needed", &span, "the type of this value isn't known here, so it can't be indexed");
                }
                Deferred::Iter { span, .. } => {
                    self.error("annotation-needed", &span, "the type of this value isn't known here, so it can't be looped over");
                }
                Deferred::Convert { from, to, span } => {
                    let (f, t) = (self.show(&from), self.show(&to));
                    self.error("type-mismatch", &span, format!("`try` can't turn a `{f}` error into `{t}`"));
                }
                // Still unknown: this reports it.
                Deferred::Variant { name, ty, span, .. } => drop(self.variant_payload(&name, &ty, &span)),
                // Still unknown: another error already covers the type.
                Deferred::Impl { .. } => {}
            }
        }
    }

    /// Try to settle one deferred constraint; give it back if its type is
    /// still unknown.
    fn try_deferred(&mut self, d: Deferred) -> Option<Deferred> {
        match d {
            Deferred::Variant { name, ty, payload, span } => {
                if matches!(self.resolve(&ty), Ty::Var(_)) {
                    return Some(Deferred::Variant { name, ty, payload, span });
                }
                if let Some((found, _)) = self.variant_payload(&name, &ty, &span) {
                    if found.len() == payload.len() {
                        for (a, b) in found.iter().zip(&payload) {
                            self.expect(a, b, &span);
                        }
                    } else {
                        self.error("type-mismatch", &span, format!("`.{name}` holds {} value(s), but {} were given", found.len(), payload.len()));
                    }
                }
                None
            }
            Deferred::Member { recv, name, result, span, trusted } => {
                if matches!(self.resolve(&recv), Ty::Var(_)) {
                    return Some(Deferred::Member { recv, name, result, span, trusted });
                }
                let outer = std::mem::replace(&mut self.trusted, trusted);
                let t = self.member(&recv, &name, &span);
                self.trusted = outer;
                self.expect(&result, &t, &span);
                None
            }
            Deferred::Index { base, idx, result, span } => match self.resolve(&base) {
                Ty::Var(_) => Some(Deferred::Index { base, idx, result, span }),
                b => {
                    let t = self.index_type(&b, &idx, &span);
                    self.expect(&result, &t, &span);
                    None
                }
            },
            Deferred::Iter { coll, elem, span } => match self.resolve(&coll) {
                Ty::Var(_) => Some(Deferred::Iter { coll, elem, span }),
                c => {
                    let t = self.elem_type(&c, &span);
                    self.expect(&elem, &t, &span);
                    None
                }
            },
            Deferred::Impl { ty, tr, span, param } => match self.implements(&ty, &tr) {
                None => Some(Deferred::Impl { ty, tr, span, param }),
                Some(true) => None,
                Some(false) => {
                    self.impl_error(&ty, &tr, &span, param);
                    None
                }
            },
            Deferred::Convert { from, to, span } => {
                let (f, t) = (self.resolve(&from), self.resolve(&to));
                if matches!(t, Ty::Var(_)) || matches!(f, Ty::Var(_)) {
                    return Some(Deferred::Convert { from, to, span });
                }
                if self.unify(&t, &f, &span).is_ok() || matches!(&t, Ty::Con(n, _) if n == "Error") {
                    return None;
                }
                if let Ty::Con(en, args) = &t {
                    if let Some(info) = self.enums.get(en) {
                        let params = info.params.clone();
                        let froms: Vec<Type> = info.variants.iter().filter(|v| v.from && v.payload.len() == 1).map(|v| v.payload[0].clone()).collect();
                        let map: HashMap<String, Ty> = params.into_iter().zip(args.iter().cloned()).collect();
                        for p in froms {
                            let pt = self.conv_type(&p, &map, &span);
                            if self.unify(&pt, &f, &span).is_ok() {
                                return None;
                            }
                        }
                    }
                }
                let (fs, ts) = (self.show(&f), self.show(&t));
                let e = self.error("type-mismatch", &span, format!("`try` can't turn a `{fs}` error into `{ts}`"));
                e.help = Some(format!("add a variant `| Name {fs} from` to `{ts}`, or name one here: `try … else .Variant`"));
                None
            }
        }
    }

    // ------------------------------------------------------------- statements

    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Let { pat, ty, value, else_, .. } => {
                let vt = self.infer(value);
                if let Some(t) = ty {
                    let at = self.conv_type(t, &HashMap::new(), &pat.span);
                    self.expect(&at, &vt, &value.span);
                }
                let mut binds = Vec::new();
                self.pat(pat, &vt, &mut binds);
                if let Some(e) = else_ {
                    self.infer(e);
                }
                for (n, t) in binds {
                    self.bind(&n, t);
                }
            }
            Stmt::Fns { fns, .. } => {
                // Local functions are monomorphic: one type per scope.
                let mut types = Vec::new();
                for f in fns {
                    let t = self.def_mono_type(f, HashMap::new());
                    self.scopes.last_mut().unwrap().insert(f.name.clone(), Binding { scheme: Scheme::mono(t.clone()), auto_call: f.unit_param && f.params.is_empty() });
                    self.local_fns.push((f, t.clone()));
                    types.push(t);
                }
                for (f, t) in fns.iter().zip(types) {
                    if let Ty::Fn(ps, r) = t {
                        self.check_fn_body(f, &ps, &r);
                    }
                }
            }
            Stmt::Const { name, value, .. } => {
                let vt = self.infer(value);
                self.bind(name, vt);
            }
            Stmt::Struct(_) | Stmt::Enum(_) | Stmt::Impl(_) | Stmt::Trait(_) | Stmt::Decl { .. } | Stmt::Mod { .. } | Stmt::Use { .. } | Stmt::Val(_) => {}
            Stmt::Assign { target, op, value, span } => {
                self.check_race(target, &target.span);
                let tt = self.place(target);
                let vt = self.infer(value);
                if let Some(op) = op {
                    self.require_kind(&tt, Kind::Num, span, &format!("`{}=`", op.text()));
                    self.int_ops.push((span.clone(), tt.clone()));
                }
                self.expect(&tt, &vt, &value.span);
            }
            Stmt::For { par, pat, iter, body, .. } => {
                let ct = self.infer(iter);
                let elem = self.fresh(Kind::Any, &iter.span);
                self.deferred.push(Deferred::Iter { coll: ct, elem: elem.clone(), span: iter.span.clone() });
                self.solve(false);
                let outside = (self.par_depth, self.jumps);
                if *par {
                    (self.par_depth, self.jumps) = (self.scopes.len(), Jumps::InPar);
                } else if self.jumps == Jumps::InPar {
                    self.jumps = Jumps::InInnerLoop;
                }
                self.scopes.push(HashMap::new());
                let mut binds = Vec::new();
                self.pat(pat, &elem, &mut binds);
                for (n, t) in binds {
                    self.bind(&n, t);
                }
                self.infer(body);
                self.scopes.pop();
                (self.par_depth, self.jumps) = outside;
            }
            Stmt::While { cond, body, .. } => {
                let c = self.infer(cond);
                self.expect(&con("bool"), &c, &cond.span);
                let jumps = self.jumps;
                if jumps == Jumps::InPar {
                    self.jumps = Jumps::InInnerLoop;
                }
                self.infer(body);
                self.jumps = jumps;
            }
            Stmt::Return { value, guard, span } => {
                self.check_jump("return", span);
                self.guard(guard);
                let vt = match value {
                    Some(v) => self.infer(v),
                    None => unit(),
                };
                let r = self.ret.last().map(|r| r.ret.clone()).unwrap_or(Ty::Error);
                let at = value.as_ref().map(|v| v.span.clone()).unwrap_or(span.clone());
                self.expect(&r, &vt, &at);
            }
            Stmt::Next { guard, span } => {
                self.check_jump("next", span);
                self.guard(guard);
            }
            Stmt::Break { guard, span } => {
                self.check_jump("break", span);
                self.guard(guard);
            }
            Stmt::Fail { value, guard, span } => {
                self.check_jump("fail", span);
                self.guard(guard);
                let vt = self.infer(value);
                let r = self.ret.last().map(|r| r.ret.clone()).unwrap_or(Ty::Error);
                let ok = self.fresh(Kind::Any, &value.span);
                let res = Ty::Con("Result".into(), vec![ok, vt]);
                self.expect(&r, &res, &value.span);
            }
            Stmt::Expr(e) => {
                self.infer(e);
            }
        }
    }

    fn guard(&mut self, g: &'a Option<Expr>) {
        if let Some(g) = g {
            let t = self.infer(g);
            self.expect(&con("bool"), &t, &g.span);
        }
    }

    /// The type of an assignment target. `m[k]` is a place on a map
    /// (D267), unlike a read.
    fn place(&mut self, target: &'a Expr) -> Ty {
        if let ExprKind::Index(base, idx) = &target.kind {
            let bt = self.infer(base);
            if let Ty::Con(n, args) = self.resolve(&bt) {
                if n == "Map" {
                    let it = self.infer(idx);
                    self.expect(&args[0], &it, &idx.span);
                    return args[1].clone();
                }
            }
        }
        self.infer(target)
    }

    /// The receiver of a method that changes it: `m[k].push x` starts with
    /// an empty Vector when `k` is new (D267).
    fn entry(&mut self, e: &'a Expr) -> Ty {
        if let ExprKind::Index(base, idx) = &e.kind {
            let bt = self.infer(base);
            let it = self.infer(idx);
            let t = match self.resolve(&bt) {
                Ty::Con(n, args) if n == "Map" => {
                    self.expect(&args[0], &it, &idx.span);
                    self.check_race(base, &base.span);
                    self.map_entries.push((e.span.clone(), args[1].clone()));
                    args[1].clone()
                }
                Ty::Var(_) => {
                    let r = self.fresh(Kind::Any, &e.span);
                    self.deferred.push(Deferred::Index { base: bt, idx: it, result: r.clone(), span: e.span.clone() });
                    r
                }
                known => self.index_type(&known, &it, &e.span),
            };
            self.expr_types.push((e, t.clone()));
            return t;
        }
        self.infer(e)
    }

    // ------------------------------------------------------------- patterns

    fn pat(&mut self, p: &'a Pat, t: &Ty, binds: &mut Vec<(String, Ty)>) {
        match &p.kind {
            PatKind::Wild => {}
            PatKind::Bind { name, .. } => binds.push((name.clone(), t.clone())),
            PatKind::Unit => self.expect(t, &unit(), &p.span),
            PatKind::Lit(e) => {
                let lt = self.infer(e);
                self.expect(t, &lt, &p.span);
            }
            PatKind::Tuple(items) => {
                let ts: Vec<Ty> = items.iter().map(|i| self.fresh(Kind::Any, &i.span)).collect();
                self.expect(t, &Ty::Tuple(ts.clone()), &p.span);
                for (i, it) in items.iter().zip(ts) {
                    self.pat(i, &it, binds);
                }
            }
            PatKind::Variant { name, args, record } => {
                // A struct pattern written with its name: `Point { x, .. }`.
                if self.structs.contains_key(name) && !self.enum_with_variant(name, t).is_some() {
                    let st = self.struct_type(name, &p.span);
                    self.expect(t, &st, &p.span);
                    if let Some((fields, _)) = record {
                        for (f, fp) in fields {
                            let ft = self.field_type(&st, f, &fp.span);
                            self.pat(fp, &ft, binds);
                        }
                    }
                    return;
                }
                let Some((payload, names)) = self.variant_payload(name, t, &p.span) else {
                    for a in args {
                        let e = Ty::Error;
                        self.pat(a, &e, binds);
                    }
                    return;
                };
                if let Some((fields, _)) = record {
                    let names = names.unwrap_or_default();
                    for (f, fp) in fields {
                        match names.iter().position(|n| n == f) {
                            Some(i) => self.pat(fp, &payload[i].clone(), binds),
                            None => {
                                self.error("type-mismatch", &fp.span, format!("`.{name}` has no field `{f}`"));
                            }
                        }
                    }
                    return;
                }
                if args.len() != payload.len() {
                    self.error("type-mismatch", &p.span, format!("`.{name}` holds {} value(s), but the pattern names {}", payload.len(), args.len()));
                    return;
                }
                for (a, at) in args.iter().zip(payload) {
                    self.pat(a, &at, binds);
                }
            }
            PatKind::Struct { fields, .. } => match self.resolve(t) {
                Ty::Con(n, _) if self.structs.contains_key(&n) => {
                    for (f, fp) in fields {
                        let ft = self.field_type(t, f, &fp.span);
                        self.pat(fp, &ft, binds);
                    }
                }
                Ty::Var(_) => {
                    self.error("annotation-needed", &p.span, "the type of this value isn't known here, so its fields can't be matched");
                }
                other => {
                    let s = self.show(&other);
                    self.error("type-mismatch", &p.span, format!("a field pattern needs a struct, found `{s}`"));
                }
            },
            PatKind::Slice { before, rest, after } => {
                let elem = self.fresh(Kind::Any, &p.span);
                let vt = Ty::Con("Vector".into(), vec![elem.clone()]);
                self.expect(t, &vt, &p.span);
                for i in before.iter().chain(after.iter()) {
                    self.pat(i, &elem, binds);
                }
                if let Some(Some(name)) = rest {
                    binds.push((name.clone(), vt));
                }
            }
            PatKind::Or(alts) => {
                let mut first: Option<Vec<(String, Ty)>> = None;
                for a in alts {
                    let mut b = Vec::new();
                    self.pat(a, t, &mut b);
                    match &first {
                        None => first = Some(b),
                        Some(f) => {
                            for (n, ty) in &b {
                                if let Some((_, ft)) = f.iter().find(|(m, _)| m == n) {
                                    let ft = ft.clone();
                                    self.expect(&ft, ty, &a.span);
                                }
                            }
                        }
                    }
                }
                binds.extend(first.unwrap_or_default());
            }
            PatKind::As(inner, name) => {
                self.pat(inner, t, binds);
                binds.push((name.clone(), t.clone()));
            }
        }
    }

    fn enum_with_variant(&self, name: &str, t: &Ty) -> Option<String> {
        if let Ty::Con(n, _) = self.resolve(t) {
            if self.enums.get(&n).is_some_and(|e| e.variants.iter().any(|v| v.name == name)) {
                return Some(n);
            }
        }
        None
    }

    /// The payload types of variant `name` of the enum `t` is (or, if `t`
    /// is unknown, the one enum that has such a variant, D257).
    fn variant_payload(&mut self, name: &str, t: &Ty, span: &Span) -> Option<(Vec<Ty>, Option<Vec<String>>)> {
        let enum_name = match self.enum_with_variant(name, t) {
            Some(n) => n,
            None => {
                let cands: Vec<String> = self.enums.iter().filter(|(_, e)| e.variants.iter().any(|v| v.name == name)).map(|(n, _)| n.clone()).collect();
                match cands.len() {
                    0 => {
                        self.error("unknown-name", span, format!("no enum in scope has a variant `{name}`"));
                        return None;
                    }
                    1 => cands[0].clone(),
                    _ => {
                        let mut c = cands;
                        c.sort();
                        let e = self.error("annotation-needed", span, format!("more than one enum has a variant `{name}`: {}", c.join(", ")));
                        e.help = Some(format!("write the path, as in `{}.{name}`", c[0]));
                        return None;
                    }
                }
            }
        };
        self.variant_enums.insert(span.clone(), enum_name.clone());
        let info = &self.enums[&enum_name];
        let params = info.params.clone();
        let v = info.variants.iter().find(|v| v.name == name).unwrap();
        let (payload_ast, names) = (v.payload.clone(), v.record.clone());
        let args: Vec<Ty> = params.iter().map(|_| self.fresh(Kind::Any, span)).collect();
        let et = Ty::Con(enum_name, args.clone());
        self.expect(t, &et, span);
        let map: HashMap<String, Ty> = params.into_iter().zip(args).collect();
        let payload = payload_ast.iter().map(|p| self.conv_type(p, &map, span)).collect();
        Some((payload, names))
    }

    /// The interface that hides something of the type `tn` from the code at
    /// `span`.
    fn interface(&self, tn: &str, span: &Span) -> Option<(&'a Interface, &'a Listed)> {
        let i = self.interfaces.iter().find(|i| i.types.contains_key(tn))?;
        if i.inside.iter().any(|r| r.contains(&span.start)) {
            return None;
        }
        Some((i, &i.types[tn]))
    }

    /// Only its own module sees inside an abstract struct (D55, D157).
    fn private_field(&mut self, tn: &str, field: &str, span: &Span) -> bool {
        let Some((i, listed)) = self.interface(tn, span) else { return false };
        if listed.fields || !self.structs.contains_key(tn) {
            return false;
        }
        let e = self.error("private", span, format!("the field `{field}` of `{tn}` is private: `{}` lists the type without its fields", i.file));
        e.help = Some("use one of its methods, or list the fields there".into());
        true
    }

    fn need_unsafe(&mut self, span: &Span, what: &str) {
        if !self.trusted {
            let e = self.error("needs-unsafe", span, format!("{what} needs `unsafe`"));
            e.help = Some("write `unsafe` before it, with a `// SAFETY:` comment that says why it is sound".into());
        }
    }

    fn private_method(&mut self, tn: &str, id: NodeId, name: &str, span: &Span) {
        if self.node_def(id).is_unsafe {
            self.need_unsafe(span, &format!("calling `{name}`"));
        }
        let NodeId::Method(n) = id else { return };
        if self.method_defs[n].2.is_some() {
            return; // a trait's method
        }
        let Some((i, listed)) = self.interface(tn, span) else { return };
        if !listed.methods.contains(name) {
            let e = self.error("private", span, format!("the method `{name}` of `{tn}` is private: `{}` doesn't list it", i.file));
            e.help = Some(format!("add a `val {name} : …` line there to make it public"));
        }
    }

    fn struct_type(&mut self, name: &str, span: &Span) -> Ty {
        let n = self.structs[name].params.len();
        let args = (0..n).map(|_| self.fresh(Kind::Any, span)).collect();
        Ty::Con(name.to_string(), args)
    }

    fn field_type(&mut self, st: &Ty, field: &str, span: &Span) -> Ty {
        let Ty::Con(n, args) = self.resolve(st) else { return Ty::Error };
        self.private_field(&n, field, span);
        let Some(info) = self.structs.get(&n) else { return Ty::Error };
        let params = info.params.clone();
        let Some((_, ft)) = info.fields.iter().find(|(f, _)| f == field) else {
            self.error("type-mismatch", span, format!("`{n}` has no field `{field}`"));
            return Ty::Error;
        };
        let ft: &Type = ft;
        let map: HashMap<String, Ty> = params.into_iter().zip(args).collect();
        self.conv_type(ft, &map, span)
    }

    // ------------------------------------------------------------- expressions

    fn infer(&mut self, e: &'a Expr) -> Ty {
        let t = self.infer_kind(e);
        self.expr_types.push((e, t.clone()));
        t
    }

    fn infer_kind(&mut self, e: &'a Expr) -> Ty {
        let span = &e.span;
        match &e.kind {
            ExprKind::Unit => unit(),
            ExprKind::Bool(_) => con("bool"),
            ExprKind::Int(n) => {
                let v = self.fresh(Kind::Int, span);
                self.int_lits.push((span.clone(), *n, v.clone()));
                v
            }
            ExprKind::Float(_) => self.fresh(Kind::Float, span),
            ExprKind::Char(_) => con("char"),
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPart::Hole { expr, spec } = p {
                        let t = self.infer(expr);
                        if spec.as_deref().is_some_and(|s| s.contains('.')) {
                            self.require_kind(&t, Kind::Float, &expr.span, "a precision in a format spec");
                        }
                        if !spec.as_deref().is_some_and(|s| s.ends_with('?')) {
                            self.need(&t, "Display", &expr.span);
                        }
                    }
                }
                con("String")
            }
            ExprKind::Tagged { parts, .. } => {
                for p in parts {
                    if let StrPart::Hole { expr, .. } = p {
                        self.infer(expr);
                    }
                }
                self.fresh(Kind::Any, span)
            }
            ExprKind::Bytes(_) => Ty::Con("Vector".into(), vec![con("u8")]),
            ExprKind::Name(n) => self.name(n, span),
            ExprKind::Variant(name) if is_ordering(name) && !self.enums.values().any(|e| e.variants.iter().any(|v| v.name == *name)) => con("Ordering"),
            ExprKind::Variant(name) => {
                let given = std::mem::take(&mut self.variant_args);
                let t = self.fresh(Kind::Any, span);
                if self.enums.values().filter(|e| e.variants.iter().any(|v| v.name == *name)).count() > 1 {
                    let payload: Vec<Ty> = (0..given).map(|_| self.fresh(Kind::Any, span)).collect();
                    self.deferred.push(Deferred::Variant { name: name.clone(), ty: t.clone(), payload: payload.clone(), span: span.clone() });
                    return if payload.is_empty() { t } else { fn_ty(payload, t) };
                }
                match self.variant_payload(name, &t, span) {
                    None => Ty::Error,
                    Some((payload, _)) if payload.is_empty() => t,
                    Some((payload, _)) => fn_ty(payload, t),
                }
            }
            ExprKind::Field(base, name) => {
                if let ExprKind::Name(tn) = &base.kind {
                    if self.lookup(tn).is_none() && self.is_type_name(tn) {
                        return self.associated(tn, name, span);
                    }
                }
                let bt = if changes_in_place(name) { self.entry(base) } else { self.infer(base) };
                let known = self.resolve(&bt);
                if self.par_depth > 0 && self.changes(&known, name) {
                    self.check_race(base, &base.span);
                }
                self.member(&bt, name, span)
            }
            ExprKind::Call(f, args) => {
                self.variant_args = if matches!(f.kind, ExprKind::Variant(_)) { args.len() } else { 0 };
                let ft = self.infer(f);
                let argv: Vec<(Option<String>, Ty, Span)> = args.iter().map(|a| (a.label.clone(), self.infer(&a.value), a.value.span.clone())).collect();
                self.atomic_call(f, args, span);
                self.call(&ft, argv, span)
            }
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, span),
            ExprKind::Unary(op, a) => {
                let t = self.infer(a);
                match op {
                    UnOp::Neg => {
                        self.require_kind(&t, Kind::Num, span, "`-`");
                        // `-128` as an `i8`: the literal fits once negated.
                        if let ExprKind::Int(n) = &a.kind {
                            if let Some(l) = self.int_lits.iter_mut().rev().find(|l| l.0 == a.span) {
                                l.1 = -*n;
                            }
                        }
                        self.int_ops.push((span.clone(), t.clone()));
                    }
                    UnOp::Not => {
                        if !matches!(self.resolve(&t), Ty::Con(ref n, _) if INTS.contains(&n.as_str())) {
                            self.expect(&con("bool"), &t, &a.span);
                        }
                    }
                    UnOp::Deref => {
                        if let Ty::Con(n, args) = self.resolve(&t) {
                            if matches!(n.as_str(), "MutPtr" | "ConstPtr") {
                                self.need_unsafe(span, "following a raw pointer");
                                return args[0].clone();
                            }
                        }
                    }
                }
                t
            }
            ExprKind::Ref { mutable, expr } => {
                if *mutable {
                    self.check_race(expr, span);
                }
                self.infer(expr)
            }
            ExprKind::Move(expr) | ExprKind::Await(expr) => self.infer(expr),
            ExprKind::Unsafe(expr) => {
                let outer = std::mem::replace(&mut self.trusted, true);
                let t = self.infer(expr);
                self.trusted = outer;
                t
            }
            ExprKind::Index(base, idx) => {
                let bt = self.infer(base);
                let it = self.infer(idx);
                match self.resolve(&bt) {
                    Ty::Var(_) => {
                        let r = self.fresh(Kind::Any, span);
                        self.deferred.push(Deferred::Index { base: bt, idx: it, result: r.clone(), span: span.clone() });
                        r
                    }
                    b => self.index_type(&b, &it, span),
                }
            }
            ExprKind::Tuple(items) => Ty::Tuple(items.iter().map(|i| self.infer(i)).collect()),
            ExprKind::Array(items) => {
                let elem = self.fresh(Kind::Any, span);
                for i in items {
                    let t = self.infer(i);
                    self.expect(&elem, &t, &i.span);
                }
                Ty::Con("Vector".into(), vec![elem])
            }
            ExprKind::Struct { name, fields } => self.struct_lit(name, fields, span),
            ExprKind::RecordUpdate { base, fields } => {
                let bt = self.infer(base);
                for (f, fe) in fields {
                    let vt = self.infer(fe);
                    if let Ty::Var(_) = self.resolve(&bt) {
                        self.deferred.push(Deferred::Member { recv: bt.clone(), name: f.clone(), result: vt, span: fe.span.clone(), trusted: self.trusted });
                        continue;
                    }
                    let ft = self.field_type(&bt, f, &fe.span);
                    self.expect(&ft, &vt, &fe.span);
                }
                bt
            }
            ExprKind::Closure { params, types, unit: u, body } => {
                self.scopes.push(HashMap::new());
                let mut ps = Vec::new();
                if *u {
                    ps.push(unit());
                }
                for (p, ty) in params.iter().zip(types) {
                    let t = match ty {
                        Some(ty) => self.conv_type(ty, &HashMap::new(), &p.span),
                        None => self.fresh(Kind::Any, &p.span),
                    };
                    let mut binds = Vec::new();
                    self.pat(p, &t, &mut binds);
                    for (n, bt) in binds {
                        self.bind(&n, bt);
                    }
                    ps.push(t);
                }
                let r = self.fresh(Kind::Any, &body.span);
                self.ret.push(RetCtx { ret: r.clone() });
                let jumps = std::mem::replace(&mut self.jumps, Jumps::Free);
                let bt = self.infer(body);
                self.jumps = jumps;
                self.expect(&r, &bt, &body.span);
                self.ret.pop();
                self.scopes.pop();
                fn_ty(ps, r)
            }
            ExprKind::Function(arms) => {
                let p = self.fresh(Kind::Any, span);
                let r = self.fresh(Kind::Any, span);
                self.arms(arms, &p, &r, span, "`function`");
                fn_ty(vec![p], r)
            }
            ExprKind::OpRef(op) => {
                let a = self.fresh(Kind::Any, span);
                match op {
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => fn_ty(vec![a.clone(), a], con("bool")),
                    _ => {
                        self.require_kind(&a, Kind::Num, span, &format!("`({})`", op.text()));
                        fn_ty(vec![a.clone(), a.clone()], a)
                    }
                }
            }
            ExprKind::If { cond, then, else_ } => {
                let c = self.infer(cond);
                self.expect(&con("bool"), &c, &cond.span);
                let tt = self.infer(then);
                match else_ {
                    Some(el) => {
                        let et = self.infer(el);
                        self.expect(&tt, &et, &last_expr_span(el));
                        tt
                    }
                    None => unit(),
                }
            }
            ExprKind::IfLet { pat, value, then, else_ } => {
                let vt = self.infer(value);
                self.scopes.push(HashMap::new());
                let mut binds = Vec::new();
                self.pat(pat, &vt, &mut binds);
                for (n, t) in binds {
                    self.bind(&n, t);
                }
                let tt = self.infer(then);
                self.scopes.pop();
                match else_ {
                    Some(el) => {
                        let et = self.infer(el);
                        self.expect(&tt, &et, &last_expr_span(el));
                        tt
                    }
                    None => unit(),
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                let st = self.infer(scrutinee);
                let r = self.fresh(Kind::Any, span);
                let head = scrutinee.span.start..scrutinee.span.end;
                let span = e.span.start..head.end;
                self.arms(arms, &st, &r, &span, "`match`");
                r
            }
            ExprKind::Block(stmts) => {
                self.scopes.push(HashMap::new());
                let mut last = unit();
                for (i, s) in stmts.iter().enumerate() {
                    if i + 1 == stmts.len() {
                        if let Stmt::Expr(e) = s {
                            last = self.infer(e);
                            continue;
                        }
                    }
                    self.stmt(s);
                }
                self.scopes.pop();
                last
            }
            ExprKind::Try { expr, label } => {
                self.check_jump("try", span);
                let t = self.infer(expr);
                self.try_type(&t, label.as_ref(), span)
            }
            ExprKind::Range { start, end, .. } => {
                let a = self.infer(start);
                let b = self.infer(end);
                self.expect(&a, &b, &end.span);
                self.require_kind(&a, Kind::Int, span, "a range");
                Ty::Con("Range".into(), vec![a])
            }
            ExprKind::Todo => {
                let t = self.fresh(Kind::Any, span);
                self.holes.push((span.clone(), t.clone()));
                t
            }
        }
    }

    fn arms(&mut self, arms: &'a [Arm], st: &Ty, r: &Ty, span: &Span, what: &str) {
        let mut rec = Vec::new();
        for arm in arms {
            self.scopes.push(HashMap::new());
            let mut binds = Vec::new();
            self.pat(&arm.pat, st, &mut binds);
            for (n, t) in binds {
                self.bind(&n, t);
            }
            if let Some(g) = &arm.guard {
                let gt = self.infer(g);
                self.expect(&con("bool"), &gt, &g.span);
            }
            let bt = self.infer(&arm.body);
            self.expect(r, &bt, &last_expr_span(&arm.body));
            self.scopes.pop();
            rec.push((&arm.pat, arm.guard.is_some()));
        }
        self.matches.push(MatchRecord { span: span.clone(), ty: st.clone(), arms: rec, what: what.to_string() });
    }

    fn try_type(&mut self, t: &Ty, label: Option<&'a TryLabel>, span: &Span) -> Ty {
        let ret = self.ret.last().map(|r| r.ret.clone()).unwrap_or(Ty::Error);
        let mut rt = self.resolve(t);
        if let Ty::Var(_) = rt {
            let ok = self.fresh(Kind::Any, span);
            let er = self.fresh(Kind::Any, span);
            let res = Ty::Con("Result".into(), vec![ok, er]);
            self.expect(&rt, &res, span);
            rt = self.resolve(&res);
        }
        let Ty::Con(n, args) = rt.clone() else {
            let s = self.show(&rt);
            self.error("type-mismatch", span, format!("`try` needs a Result or an Option, found `{s}`"));
            return Ty::Error;
        };
        let (out, failure) = match n.as_str() {
            "Option" => (args[0].clone(), None),
            "Result" => (args[0].clone(), Some(args[1].clone())),
            _ => {
                let s = self.show(&rt);
                self.error("type-mismatch", span, format!("`try` needs a Result or an Option, found `{s}`"));
                return Ty::Error;
            }
        };
        match (label, failure) {
            (None, None) => {
                let inner = self.fresh(Kind::Any, span);
                let o = Ty::Con("Option".into(), vec![inner]);
                if self.unify(&ret, &o, span).is_err() {
                    let s = self.show(&ret);
                    let e = self.error("type-mismatch", span, format!("`try` on an Option needs the function to return an Option, but it returns `{s}`"));
                    e.help = Some("say which error `None` becomes: `try … else \"context\"` or `try … else .Variant`".into());
                }
            }
            (None, Some(err)) => {
                let ok = self.fresh(Kind::Any, span);
                let fe = self.fresh(Kind::Any, span);
                let r = Ty::Con("Result".into(), vec![ok, fe.clone()]);
                if self.unify(&ret, &r, span).is_err() {
                    let s = self.show(&ret);
                    self.error("type-mismatch", span, format!("`try` on a Result needs the function to return a Result, but it returns `{s}`"));
                } else {
                    self.deferred.push(Deferred::Convert { from: err, to: fe, span: span.clone() });
                }
            }
            (Some(TryLabel::Context(c)), _) => {
                self.infer(c);
                let ok = self.fresh(Kind::Any, span);
                let r = Ty::Con("Result".into(), vec![ok, con("Error")]);
                self.expect(&ret, &r, span);
            }
            (Some(TryLabel::Variant { name, payload }), failure) => {
                let ok = self.fresh(Kind::Any, span);
                let fe = self.fresh(Kind::Any, span);
                let r = Ty::Con("Result".into(), vec![ok, fe.clone()]);
                self.expect(&ret, &r, span);
                if let Some((ps, _)) = self.variant_payload(name, &fe, span) {
                    let given: Vec<Ty> = match (payload, failure) {
                        (Some(p), _) => vec![self.infer(p)],
                        (None, Some(e)) => vec![e],
                        (None, None) => vec![],
                    };
                    if ps.len() != given.len() {
                        self.error("type-mismatch", span, format!("`.{name}` holds {} value(s), but `try` gives it {}", ps.len(), given.len()));
                    } else {
                        for (p, g) in ps.iter().zip(given) {
                            self.expect(p, &g, span);
                        }
                    }
                }
            }
        }
        out
    }

    fn binary(&mut self, op: BinOp, a: &'a Expr, b: &'a Expr, span: &Span) -> Ty {
        use BinOp::*;
        if op == Pipe {
            // `x |> f a` means `f x a` (D149); `x |> try f` applies, then `try`.
            let lt = self.infer(a);
            let (step, label) = match &b.kind {
                ExprKind::Try { expr, label } => {
                    self.check_jump("try", &b.span);
                    (&**expr, Some(label.as_ref()))
                }
                _ => (b, None),
            };
            let (ft, mut argv) = match &step.kind {
                ExprKind::Call(f, args) => {
                    let ft = self.infer(f);
                    (ft, args.iter().map(|x| (x.label.clone(), self.infer(&x.value), x.value.span.clone())).collect())
                }
                _ => (self.infer(step), Vec::new()),
            };
            argv.insert(0, (None, lt, a.span.clone()));
            let r = self.call(&ft, argv, span);
            if label.is_some() {
                // `x |> try f`: the type before the `try`.
                self.expr_types.push((b, r.clone()));
            }
            return match label {
                Some(l) => self.try_type(&r, l, span),
                None => r,
            };
        }
        let lt = self.infer(a);
        let rt = self.infer(b);
        match op {
            Add | Sub | Mul | Div | Rem => {
                if matches!(self.resolve(&lt), Ty::Con(ref n, _) if n == "String") && op == Add {
                    let e = self.error("type-mismatch", span, "String has no `+`");
                    e.help = Some("build the string with holes: \"#{a}#{b}\"".into());
                    return con("String");
                }
                self.expect(&lt, &rt, &b.span);
                self.require_kind(&lt, Kind::Num, span, &format!("`{}`", op.text()));
                self.int_ops.push((span.clone(), lt.clone()));
                lt
            }
            WrapAdd | WrapSub | WrapMul | Shl | Xor => {
                self.expect(&lt, &rt, &b.span);
                self.int_ops.push((span.clone(), lt.clone()));
                if op == Xor && matches!(self.resolve(&lt), Ty::Con(ref n, _) if n == "bool") {
                    return lt;
                }
                self.require_kind(&lt, Kind::Int, span, &format!("`{}`", op.text()));
                lt
            }
            Shr | Compose => {
                if let (Ty::Fn(..), _) | (_, Ty::Fn(..)) = (self.resolve(&lt), self.resolve(&rt)) {
                    // `f >> g` is `fun x -> g (f x)` (D322).
                    let x = self.fresh(Kind::Any, span);
                    let m = self.fresh(Kind::Any, span);
                    let r = self.fresh(Kind::Any, span);
                    self.expect(&fn_ty(vec![x.clone()], m.clone()), &lt, &a.span);
                    self.expect(&fn_ty(vec![m], r.clone()), &rt, &b.span);
                    return fn_ty(vec![x], r);
                }
                self.expect(&lt, &rt, &b.span);
                self.require_kind(&lt, Kind::Int, span, "`>>`");
                lt
            }
            And | Or => {
                if matches!(self.resolve(&lt), Ty::Con(ref n, _) if INTS.contains(&n.as_str())) {
                    self.expect(&lt, &rt, &b.span);
                    return lt;
                }
                self.expect(&con("bool"), &lt, &a.span);
                self.expect(&con("bool"), &rt, &b.span);
                con("bool")
            }
            Eq | Ne => {
                self.expect(&lt, &rt, &b.span);
                self.need(&lt, "Eq", span);
                con("bool")
            }
            Lt | Le | Gt | Ge => {
                self.expect(&lt, &rt, &b.span);
                self.need(&lt, "Compare", span);
                con("bool")
            }
            Pipe => unreachable!(),
        }
    }

    fn call(&mut self, ft: &Ty, args: Vec<(Option<String>, Ty, Span)>, span: &Span) -> Ty {
        match self.resolve(ft) {
            Ty::Error => Ty::Error,
            Ty::Fn(params, ret) => {
                let mut args = args;
                // `f ()` on a function that takes `()`.
                if params.len() == 1 && matches!(self.resolve(&params[0].ty), Ty::Tuple(ref t) if t.is_empty()) && args.is_empty() {
                    args.push((None, unit(), span.clone()));
                }
                let positional: Vec<&FnParam> = params.iter().filter(|p| p.label.is_none()).collect();
                let given: Vec<&(Option<String>, Ty, Span)> = args.iter().filter(|a| a.0.is_none()).collect();
                if positional.len() != given.len() {
                    let n = positional.len();
                    let e = self.error(
                        "type-mismatch",
                        span,
                        format!("this takes {n} argument{}, but {} {} given", if n == 1 { "" } else { "s" }, given.len(), if given.len() == 1 { "was" } else { "were" }),
                    );
                    e.help = Some("there is no currying: a call passes every argument that has no default (D145)".into());
                    for (_, at, aspan) in &args {
                        let _ = self.unify(at, &Ty::Error, aspan);
                    }
                    return *ret;
                }
                for (p, (_, at, aspan)) in positional.iter().zip(given.iter()) {
                    let pt = p.ty.clone();
                    self.expect(&pt, at, aspan);
                }
                for (label, at, aspan) in args.iter().filter(|a| a.0.is_some()) {
                    let l = label.as_ref().unwrap();
                    match params.iter().find(|p| p.label.as_ref() == Some(l)) {
                        Some(p) => {
                            let pt = p.ty.clone();
                            self.expect(&pt, at, aspan);
                        }
                        None => {
                            self.error("type-mismatch", aspan, format!("there is no parameter `~{l}`"));
                        }
                    }
                }
                for p in params.iter().filter(|p| p.label.is_some() && !p.optional) {
                    if !args.iter().any(|a| a.0 == p.label) {
                        self.error("type-mismatch", span, format!("the labelled argument `~{}` is missing", p.label.as_ref().unwrap()));
                    }
                }
                *ret
            }
            Ty::Var(_) => {
                let ret = self.fresh(Kind::Any, span);
                let f = Ty::Fn(args.iter().map(|(l, t, _)| FnParam { label: l.clone(), ty: t.clone(), optional: false }).collect(), Box::new(ret.clone()));
                self.expect(ft, &f, span);
                ret
            }
            other => {
                let s = self.show(&other);
                self.error("type-mismatch", span, format!("a `{s}` can't be called"));
                Ty::Error
            }
        }
    }

    fn struct_lit(&mut self, name: &'a [String], fields: &'a [(String, Expr)], span: &Span) -> Ty {
        if let Some(vname) = name[0].strip_prefix('.') {
            let t = self.fresh(Kind::Any, span);
            let Some((payload, names)) = self.variant_payload(vname, &t, span) else { return Ty::Error };
            let names = names.unwrap_or_default();
            for (f, fe) in fields {
                let vt = self.infer(fe);
                match names.iter().position(|n| n == f) {
                    Some(i) => self.expect(&payload[i].clone(), &vt, &fe.span),
                    None => {
                        self.error("type-mismatch", &fe.span, format!("`.{vname}` has no field `{f}`"));
                    }
                }
            }
            return t;
        }
        let tname = name.last().unwrap();
        let st = if tname == "Self" {
            self.self_ty.last().cloned().unwrap_or(Ty::Error)
        } else if self.structs.contains_key(tname) {
            self.struct_type(tname, span)
        } else {
            self.error("unknown-name", span, format!("no struct named `{tname}`"));
            return Ty::Error;
        };
        let Ty::Con(sn, _) = self.resolve(&st) else { return Ty::Error };
        if let Some((i, listed)) = self.interface(&sn, span) {
            if !listed.fields {
                let e = self.error("private", span, format!("`{sn}` can't be built here: `{}` lists it without its fields", i.file));
                e.help = Some("call a function of its module that makes one".into());
                return st;
            }
        }
        let declared: Vec<String> = self.structs.get(&sn).map(|s| s.fields.iter().map(|f| f.0.clone()).collect()).unwrap_or_default();
        for (f, fe) in fields {
            let ft = self.field_type(&st, f, &fe.span);
            let vt = self.infer(fe);
            self.expect(&ft, &vt, &fe.span);
        }
        for d in declared {
            if !fields.iter().any(|(f, _)| *f == d) {
                self.error("type-mismatch", span, format!("the field `{d}` of `{sn}` is missing"));
            }
        }
        st
    }

    fn is_type_name(&self, n: &str) -> bool {
        self.structs.contains_key(n) || self.enums.contains_key(n) || crate::builtins::is_builtin_type(n) || n == "Self"
    }

    fn name(&mut self, n: &str, span: &Span) -> Ty {
        if let Some(b) = self.lookup(n) {
            // A top-level function: its node's type (generalised once checked).
            if self.scopes[0].get(n).is_some_and(|g| matches!(g.scheme.ty, Ty::Error)) && self.lookup_is_global(n) {
                if let Some(i) = self.free_fns.iter().position(|f| f.name == n) {
                    if self.free_fns[i].is_unsafe {
                        self.need_unsafe(span, &format!("calling `{n}`"));
                    }
                    let t = self.node_scheme_ty(NodeId::Free(i), span);
                    return if b.auto_call { self.call(&t, vec![], span) } else { t };
                }
            }
            let t = self.instantiate(&b.scheme, span);
            return if b.auto_call { self.call(&t, vec![], span) } else { t };
        }
        match n {
            "Some" | "Ok" | "Err" | "None" => {
                let t = self.fresh(Kind::Any, span);
                return match self.variant_payload(n, &t, span) {
                    Some((p, _)) if p.is_empty() => t,
                    Some((p, _)) => fn_ty(p, t),
                    None => Ty::Error,
                };
            }
            "print" | "eprint" | "log" | "drop" => return self.sig("T -> ()", span),
            _ => {}
        }
        if self.is_type_name(n) {
            let e = self.error("type-mismatch", span, format!("`{n}` is a type, not a value"));
            e.help = Some(format!("call one of its functions, as in `{n}.new`"));
            return Ty::Error;
        }
        let near = self.nearest_name(n);
        let e = self.error("unknown-name", span, format!("`{n}` is not defined"));
        if let Some(m) = near {
            e.help = Some(format!("did you mean `{m}`?"));
        }
        Ty::Error
    }

    /// The name in scope closest to `n`, if one is a typo away.
    fn nearest_name(&self, n: &str) -> Option<String> {
        let mut best: Option<(usize, String)> = None;
        for s in &self.scopes {
            for k in s.keys() {
                let d = edit_distance(n, k);
                if d <= 2 && d < n.len() && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, k.clone()));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn lookup_is_global(&self, n: &str) -> bool {
        !self.scopes[1..].iter().any(|s| s.contains_key(n))
    }

    // ------------------------------------------------------------- members

    /// `t.name`: a field, a method (called when it takes no arguments,
    /// D310), or a tuple element.
    fn member(&mut self, t: &Ty, name: &str, span: &Span) -> Ty {
        let rt = self.resolve(t);
        match &rt {
            Ty::Error => return Ty::Error,
            Ty::Var(_) => {
                let r = self.fresh(Kind::Any, span);
                self.deferred.push(Deferred::Member { recv: t.clone(), name: name.to_string(), result: r.clone(), span: span.clone(), trusted: self.trusted });
                return r;
            }
            Ty::Tuple(items) => {
                if let Ok(i) = name.parse::<usize>() {
                    if let Some(x) = items.get(i) {
                        return x.clone();
                    }
                }
            }
            _ => {}
        }
        if let Ty::Param(p) = &rt {
            let bounds = self.params[*p as usize].bounds.clone();
            for b in &bounds {
                if let Some(v) = self.trait_val(b, name) {
                    return self.val_member(v, &rt, span);
                }
            }
            if name == "clone" {
                return rt;
            }
            let pn = self.params[*p as usize].name.clone();
            let e = self.error("missing-impl", span, format!("`{pn}` has no method `{name}`"));
            e.help = Some(if bounds.is_empty() {
                format!("`{pn}` has no bounds, so nothing is known about it: add one, as in `<{pn}: Shape>`")
            } else {
                format!("its bounds ({}) don't have `{name}`", bounds.join(", "))
            });
            return Ty::Error;
        }
        let Ty::Con(tn, _) = &rt else {
            let s = self.show(&rt);
            self.error("type-mismatch", span, format!("a `{s}` has no field or method `{name}`"));
            return Ty::Error;
        };
        if self.structs.get(tn).is_some_and(|s| s.fields.iter().any(|(f, _)| f == name)) {
            return self.field_type(&rt, name, span);
        }
        if let Some(id) = self.methods.get(tn).and_then(|ms| ms.iter().find(|(m, _)| m == name)).map(|(_, id)| *id) {
            self.private_method(tn, id, name, span);
            let def = self.node_def(id);
            let ft = self.node_scheme_ty(id, span);
            let Ty::Fn(params, ret) = ft else { return Ty::Error };
            if def.receiver.is_none() {
                self.error("type-mismatch", span, format!("`{name}` has no `self`: call it as `{tn}.{name}`"));
                return Ty::Error;
            }
            let recv_ty = params[0].ty.clone();
            self.expect(&recv_ty, &rt, span);
            let rest: Vec<FnParam> = params[1..].to_vec();
            if rest.is_empty() && !def.unit_param {
                return *ret;
            }
            return Ty::Fn(rest, ret);
        }
        // A trait method the impl doesn't override: the trait's `val` line.
        for tr in self.impls.get(tn).cloned().unwrap_or_default() {
            if let Some(v) = self.trait_val(&tr, name) {
                return self.val_member(v, &rt, span);
            }
        }
        let key = builtin_key(tn);
        if let Some(sig) = builtin_method(key, name) {
            if key.ends_with("Ptr") && !matches!(name, "is_null" | "as_const") {
                self.need_unsafe(span, &format!("`{name}` on a raw pointer"));
            }
            if let (Ty::Con(_, args), "Vector") = (&rt, key) {
                match name {
                    "sort" | "max" | "min" => self.need(&args[0], "Ord", span),
                    "contains" => self.need(&args[0], "Eq", span),
                    _ => {}
                }
            }
            let st = self.sig(sig, span);
            let Ty::Fn(params, ret) = st else { return st };
            // The receiver: a Range works as a Vector of its items.
            let recv = match (&rt, key) {
                (Ty::Con(n, args), "Vector") if n == "Range" => Ty::Con("Vector".into(), args.clone()),
                _ => rt.clone(),
            };
            let p0 = params[0].ty.clone();
            self.expect(&p0, &recv, span);
            if name == "sum" {
                self.require_kind(&ret, Kind::Num, span, "`sum`");
            }
            if key == "Atomic" && name.starts_with("fetch_") {
                self.require_kind(&ret, Kind::Int, span, &format!("`{name}`"));
            }
            let rest: Vec<FnParam> = params[1..].to_vec();
            if rest.is_empty() {
                return *ret;
            }
            return Ty::Fn(rest, ret);
        }
        if (name == "clone" || name == "share") && tn != "Atomic" {
            return rt;
        }
        let s = self.show(&rt);
        self.error("type-mismatch", span, format!("a `{s}` has no field or method `{name}`"));
        Ty::Error
    }

    /// `Type.name`: a function without `self`, a variant, or a built-in.
    fn associated(&mut self, tn: &str, name: &str, span: &Span) -> Ty {
        let tn = if tn == "Self" {
            match self.self_ty.last().map(|t| self.resolve(t)) {
                Some(Ty::Con(n, _)) => n,
                _ => return Ty::Error,
            }
        } else {
            tn.to_string()
        };
        if let Some(id) = self.methods.get(&tn).and_then(|ms| ms.iter().find(|(m, _)| m == name)).map(|(_, id)| *id) {
            self.private_method(&tn, id, name, span);
            let def = self.node_def(id);
            let ft = self.node_scheme_ty(id, span);
            if def.params.is_empty() && def.receiver.is_none() {
                return self.call(&ft, vec![], span);
            }
            return ft;
        }
        if self.enums.get(&tn).is_some_and(|e| e.variants.iter().any(|v| v.name == name)) {
            let t = self.fresh(Kind::Any, span);
            let et = {
                let n = self.enums[&tn].params.len();
                let args = (0..n).map(|_| self.fresh(Kind::Any, span)).collect();
                Ty::Con(tn.clone(), args)
            };
            self.expect(&t, &et, span);
            return match self.variant_payload(name, &t, span) {
                Some((p, _)) if p.is_empty() => t,
                Some((p, _)) => fn_ty(p, t),
                None => Ty::Error,
            };
        }
        if let Some(sig) = builtin_static(&tn, name) {
            if (tn.as_str(), name) == ("Intrinsics", "free") {
                self.need_unsafe(span, "freeing memory");
            }
            let s = sig.replace("Self", &tn);
            let t = self.sig(&s, span);
            if let (Ty::Fn(ps, _), "Atomic") = (&t, tn.as_str()) {
                self.need(&ps[0].ty, ATOMIC, span);
            }
            return t;
        }
        // `String.trim`, `Vector.len`: a method as a function value.
        let key = builtin_key(&tn);
        if let Some(sig) = builtin_method(key, name) {
            return self.sig(sig, span);
        }
        self.error("unknown-name", span, format!("`{tn}.{name}` isn't defined"));
        Ty::Error
    }

    fn index_type(&mut self, b: &Ty, idx: &Ty, span: &Span) -> Ty {
        match b {
            Ty::Con(n, args) if n == "Vector" => {
                if let Ty::Con(r, ra) = self.resolve(idx) {
                    if r == "Range" {
                        self.expect(&con("usize"), &ra[0], span);
                        return b.clone();
                    }
                }
                self.expect(&con("usize"), idx, span);
                args[0].clone()
            }
            Ty::Con(n, _) if n == "Map" => {
                let e = self.error("type-mismatch", span, "reading `m[k]` isn't allowed");
                e.help = Some("write `m.get k`, which returns an Option (D267)".into());
                Ty::Error
            }
            Ty::Error => Ty::Error,
            other => {
                let s = self.show(other);
                self.error("type-mismatch", span, format!("a `{s}` can't be indexed"));
                Ty::Error
            }
        }
    }

    fn elem_type(&mut self, c: &Ty, span: &Span) -> Ty {
        match c {
            Ty::Con(n, args) if n == "Vector" || n == "Range" => args[0].clone(),
            Ty::Con(n, args) if n == "Map" => Ty::Tuple(vec![args[0].clone(), args[1].clone()]),
            Ty::Con(n, _) if n == "String" => {
                let e = self.error("type-mismatch", span, "a String can't be looped over directly");
                e.help = Some("loop over `.chars`, `.bytes`, `.lines` or `.words`".into());
                Ty::Error
            }
            Ty::Con(n, _) if self.methods.get(n).is_some_and(|ms| ms.iter().any(|(m, _)| m == "next")) => {
                let nt = self.member(c, "next", span);
                let item = self.fresh(Kind::Any, span);
                self.expect(&Ty::Con("Option".into(), vec![item.clone()]), &nt, span);
                item
            }
            Ty::Error => Ty::Error,
            other => {
                let s = self.show(other);
                self.error("type-mismatch", span, format!("a `{s}` can't be looped over"));
                Ty::Error
            }
        }
    }

    // ------------------------------------------------------------- the end

    fn finish(&mut self) {
        // Literals that don't fit their type (D44).
        for (span, n, t) in std::mem::take(&mut self.int_lits) {
            if let Ty::Con(name, _) = self.resolve(&t) {
                if INTS.contains(&name.as_str()) {
                    let (lo, hi) = int_range(&name);
                    if n < lo || n > hi {
                        let e = self.error("type-mismatch", &span, format!("`{n}` doesn't fit in a `{name}`"));
                        e.label = Some(format!("a `{name}` holds {lo} to {hi}"));
                    }
                }
            }
        }
        // Typed holes report what they need.
        for (span, t) in std::mem::take(&mut self.holes) {
            let s = self.show(&t);
            let e = self.error("typed-hole", &span, format!("this hole needs a value of type `{s}`"));
            e.label = Some(format!("expected `{s}`"));
        }
        // Exhaustiveness.
        for m in std::mem::take(&mut self.matches) {
            let ty = self.zonk(&m.ty);
            if matches!(ty, Ty::Var(_) | Ty::Error) {
                continue;
            }
            let rows: Vec<Vec<SPat>> = m.arms.iter().filter(|(_, guarded)| !guarded).flat_map(|(p, _)| expand_or(&self.simplify(p))).map(|p| vec![p]).collect();
            if let Some(w) = self.missing(&rows, std::slice::from_ref(&ty)) {
                let tname = self.show(&ty);
                let e = self.error("non-exhaustive", &m.span, format!("this {} doesn't cover every `{tname}`", m.what));
                e.label = Some(format!("not matched: `{}`", w[0]));
                e.help = Some(format!("add the missing arm, with a typed hole for its result: `| {} -> ???`", w[0]));
            }
        }
        // Numbers with no type (D24), reported once each.
        let mut seen = HashSet::new();
        for v in 0..self.vars.len() {
            if self.vars[v].link.is_some() {
                continue;
            }
            let kind = self.vars[v].kind;
            if matches!(kind, Kind::Int | Kind::Num) && seen.insert(v) {
                let span = self.vars[v].born_at.clone();
                let e = self.error("annotation-needed", &span, "the type of this number isn't known");
                e.label = Some("integers have no default type (D24)".into());
                e.help = Some("annotate a binding or parameter it flows into, as in `let n: u32 = …` or `let f (n: u32) = …`".into());
            }
        }
        // Many literals can share one open type; keep the first per line.
        let mut lines = HashSet::new();
        self.errors.retain(|e| e.code != "annotation-needed" || !e.message.contains("number") || lines.insert(e.span.start));
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Int => "an integer",
        Kind::Float => "a float",
        Kind::Num => "a number",
        Kind::Any => "a value",
    }
}

/// Built-in methods that change a collection, and so may start a new entry
/// of a Map.
pub fn changes_in_place(name: &str) -> bool {
    matches!(name, "push" | "push_str" | "insert" | "extend")
}

/// The memory orderings an atomic operation can name (D131).
pub fn is_ordering(name: &str) -> bool {
    matches!(name, "Relaxed" | "Acquire" | "Release" | "AcqRel" | "SeqCst")
}

/// Not a trait: the constraint on the `T` of an `Atomic<T>` (D343).
const ATOMIC: &str = "atomic";

pub const RACE_HELP: &str = "count in an `Atomic`, or change the item itself with `par for mut`";

fn builtin_alias(n: &str) -> String {
    match n {
        "Vec" | "List" => "Vector".into(),
        other => other.to_string(),
    }
}

fn builtin_key(tn: &str) -> &str {
    match tn {
        t if INTS.contains(&t) => "int",
        t if FLOATS.contains(&t) => "float",
        "Range" => "Vector",
        other => other,
    }
}

/// Signatures of the standard library stand-ins (`builtins.rs`); the
/// receiver is the first parameter.
fn builtin_method(key: &str, name: &str) -> Option<&'static str> {
    Some(match (key, name) {
        ("String", "len") => "String -> usize",
        ("String", "is_empty") => "String -> bool",
        ("String", "lower" | "upper" | "trim" | "clone" | "share") => "String -> String",
        ("String", "lines" | "words") => "String -> Vector<String>",
        ("String", "chars") => "String -> Vector<char>",
        ("String", "bytes") => "String -> Vector<u8>",
        ("String", "parse") => "String -> Result<N, String>",
        ("String", "push_str") => "String -> String -> ()",
        ("String", "push") => "String -> char -> ()",
        ("String", "contains" | "starts_with" | "ends_with") => "String -> String -> bool",
        ("String", "split") => "String -> String -> Vector<String>",
        ("String", "replace") => "String -> String -> String -> String",
        ("String", "repeat") => "String -> usize -> String",
        ("String", "find") => "String -> String -> usize?",
        ("Vector", "len" | "count") => "Vector<T> -> usize",
        ("Vector", "is_empty") => "Vector<T> -> bool",
        ("Vector", "pop" | "first" | "last") => "Vector<T> -> T?",
        ("Vector", "clone" | "share" | "iter") => "Vector<T> -> Vector<T>",
        ("Vector", "sum") => "Vector<T> -> T",
        ("Vector", "max" | "min") => "Vector<T> -> T?",
        ("Vector", "reverse" | "sort") => "Vector<T> -> ()",
        ("Vector", "enumerate") => "Vector<T> -> Vector<(usize, T)>",
        ("Vector", "push") => "Vector<T> -> T -> ()",
        ("Vector", "get") => "Vector<T> -> usize -> T?",
        ("Vector", "contains") => "Vector<T> -> T -> bool",
        ("Vector", "insert") => "Vector<T> -> usize -> T -> ()",
        ("Vector", "remove") => "Vector<T> -> usize -> T",
        ("Vector", "map") => "Vector<T> -> (T -> U) -> Vector<U>",
        ("Vector", "filter") => "Vector<T> -> (T -> bool) -> Vector<T>",
        ("Vector", "fold") => "Vector<T> -> A -> (A -> T -> A) -> A",
        ("Vector", "any" | "all") => "Vector<T> -> (T -> bool) -> bool",
        ("Vector", "find") => "Vector<T> -> (T -> bool) -> T?",
        ("Vector", "join") => "Vector<T> -> String -> String",
        ("Vector", "zip") => "Vector<T> -> Vector<U> -> Vector<(T, U)>",
        ("Vector", "sort_by") => "Vector<T> -> (T -> K) -> ()",
        ("Vector", "extend") => "Vector<T> -> Vector<T> -> ()",
        ("Vector", "take" | "skip") => "Vector<T> -> usize -> Vector<T>",
        ("MutPtr", "read") => "MutPtr<T> -> T",
        ("MutPtr", "write") => "MutPtr<T> -> T -> ()",
        ("MutPtr", "add") => "MutPtr<T> -> usize -> MutPtr<T>",
        ("MutPtr", "copy_from") => "MutPtr<T> -> MutPtr<T> -> usize -> ()",
        ("MutPtr", "as_const") => "MutPtr<T> -> ConstPtr<T>",
        ("MutPtr", "is_null") => "MutPtr<T> -> bool",
        ("ConstPtr", "read") => "ConstPtr<T> -> T",
        ("ConstPtr", "add") => "ConstPtr<T> -> usize -> ConstPtr<T>",
        ("ConstPtr", "is_null") => "ConstPtr<T> -> bool",
        ("Atomic", "load") => "Atomic<T> -> Ordering -> T",
        ("Atomic", "store") => "Atomic<T> -> T -> Ordering -> ()",
        ("Atomic", "swap") => "Atomic<T> -> T -> Ordering -> T",
        ("Atomic", "fetch_add" | "fetch_sub") => "Atomic<N> -> N -> Ordering -> N",
        ("Map", "len") => "Map<K, V> -> usize",
        ("Map", "is_empty") => "Map<K, V> -> bool",
        ("Map", "keys") => "Map<K, V> -> Vector<K>",
        ("Map", "values") => "Map<K, V> -> Vector<V>",
        ("Map", "clone" | "share") => "Map<K, V> -> Map<K, V>",
        ("Map", "get" | "remove") => "Map<K, V> -> K -> V?",
        ("Map", "insert") => "Map<K, V> -> K -> V -> V?",
        ("Map", "contains_key") => "Map<K, V> -> K -> bool",
        ("int", "abs") => "N -> N",
        ("int", "pow") => "N -> u32 -> N",
        ("int", "min" | "max") => "N -> N -> N",
        ("float", "sqrt" | "abs" | "floor" | "ceil" | "round") => "N -> N",
        ("float", "ieee_eq") => "N -> N -> bool",
        ("float", "min" | "max") => "N -> N -> N",
        ("float", "total_cmp") => "N -> N -> i32",
        ("char", "is_digit" | "is_alphabetic" | "is_whitespace" | "is_uppercase" | "is_lowercase") => "char -> bool",
        ("char", "to_digit") => "char -> u32?",
        ("char", "lower" | "upper") => "char -> char",
        ("Option", "is_some" | "is_none") => "T? -> bool",
        ("Option", "unwrap") => "T? -> T",
        ("Option", "expect") => "T? -> String -> T",
        ("Option", "unwrap_or") => "T? -> T -> T",
        ("Option", "unwrap_or_else") => "T? -> (() -> T) -> T",
        ("Option", "map") => "T? -> (T -> U) -> U?",
        ("Result", "is_ok" | "is_err") => "Result<T, E> -> bool",
        ("Result", "unwrap") => "Result<T, E> -> T",
        ("Result", "expect") => "Result<T, E> -> String -> T",
        ("Result", "unwrap_or") => "Result<T, E> -> T -> T",
        ("Result", "map") => "Result<T, E> -> (T -> U) -> Result<U, E>",
        ("Result", "map_err") => "Result<T, E> -> (E -> F) -> Result<T, F>",
        _ => return None,
    })
}

fn builtin_static(tn: &str, name: &str) -> Option<&'static str> {
    Some(match (tn, name) {
        ("Vector" | "List", "new") => "Vector<T>",
        ("Vector" | "List", "from") => "Vector<T> -> Vector<T>",
        ("Vector" | "List", "filled") => "usize -> T -> Vector<T>",
        ("Vector" | "List", "with_capacity") => "usize -> Vector<T>",
        ("Map", "new") => "Map<K, V>",
        ("Atomic", "new") => "T -> Atomic<T>",
        ("String", "new") => "String",
        ("String", "from") => "T -> String",
        ("Fs", "read") => "String -> Result<String, Io.Error>",
        ("Fs", "write") => "String -> T -> Result<(), Io.Error>",
        ("Io", "read_line") => "String?",
        ("Ptr", "null_mut") => "MutPtr<T>",
        ("Ptr", "null") => "ConstPtr<T>",
        ("Ptr", "from_mut") => "T -> MutPtr<T>",
        ("Ptr", "from_ref") => "T -> ConstPtr<T>",
        ("Intrinsics", "alloc") => "usize -> MutPtr<T>",
        ("Intrinsics", "debug_check") => "bool -> ()",
        ("Intrinsics", "free") => "MutPtr<T> -> usize -> ()",
        ("Intrinsics", "entropy") => "u32",
        ("Intrinsics", "hash") => "T -> u64 -> u64",
        ("Intrinsics", "replace") => "T -> T -> T",
        (t, "from") if INTS.contains(&t) || FLOATS.contains(&t) || t == "char" => "A -> Self",
        (t, "try_from") if INTS.contains(&t) || t == "char" => "A -> Result<Self, String>",
        (t, "MAX" | "MIN") if INTS.contains(&t) => "Self",
        (t, "PI") if FLOATS.contains(&t) => "Self",
        _ => return None,
    })
}

fn collect_letters(t: &Type, f: &mut impl FnMut(&str)) {
    match t {
        Type::Path { segments, args } => {
            if segments.len() == 1 && segments[0].len() == 1 && segments[0].chars().all(|c| c.is_ascii_uppercase()) {
                f(&segments[0]);
            }
            args.iter().for_each(|a| collect_letters(a, f));
        }
        Type::Ref { inner, .. } | Type::Ptr { inner, .. } | Type::Slice(inner) | Type::Option(inner) => collect_letters(inner, f),
        Type::Array { elem, .. } => collect_letters(elem, f),
        Type::Tuple(items) => items.iter().for_each(|a| collect_letters(a, f)),
        Type::Fn { params, ret } => {
            params.iter().for_each(|a| collect_letters(a, f));
            collect_letters(ret, f);
        }
        Type::Infer => {}
    }
}

fn last_expr_span(e: &Expr) -> Span {
    if let ExprKind::Block(stmts) = &e.kind {
        if let Some(Stmt::Expr(last)) = stmts.last() {
            return last_expr_span(last);
        }
    }
    e.span.clone()
}

/// The names an expression mentions, for finding what a local function
/// captures.
pub fn names_in(e: &Expr, names: &mut Vec<String>) {
    refs_expr(e, names, &mut Vec::new());
}

/// Names and member names an expression mentions, for the call graph.
fn refs_expr(e: &Expr, names: &mut Vec<String>, members: &mut Vec<String>) {
    match &e.kind {
        ExprKind::Name(n) => names.push(n.clone()),
        ExprKind::Field(a, m) => {
            members.push(m.clone());
            refs_expr(a, names, members);
        }
        ExprKind::Call(f, args) => {
            refs_expr(f, names, members);
            args.iter().for_each(|a| refs_expr(&a.value, names, members));
        }
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
            refs_expr(a, names, members);
            refs_expr(b, names, members);
        }
        ExprKind::Range { start, end, .. } => {
            refs_expr(start, names, members);
            refs_expr(end, names, members);
        }
        ExprKind::Unary(_, a) | ExprKind::Move(a) | ExprKind::Unsafe(a) | ExprKind::Await(a) => refs_expr(a, names, members),
        ExprKind::Ref { expr, .. } => refs_expr(expr, names, members),
        ExprKind::Try { expr, label } => {
            refs_expr(expr, names, members);
            match label {
                Some(TryLabel::Context(c)) => refs_expr(c, names, members),
                Some(TryLabel::Variant { payload: Some(p), .. }) => refs_expr(p, names, members),
                _ => {}
            }
        }
        ExprKind::Tuple(items) | ExprKind::Array(items) => items.iter().for_each(|i| refs_expr(i, names, members)),
        ExprKind::Struct { fields, .. } => fields.iter().for_each(|(_, v)| refs_expr(v, names, members)),
        ExprKind::RecordUpdate { base, fields } => {
            refs_expr(base, names, members);
            fields.iter().for_each(|(_, v)| refs_expr(v, names, members));
        }
        ExprKind::Closure { body, .. } => refs_expr(body, names, members),
        ExprKind::Function(arms) => arms.iter().for_each(|a| {
            refs_expr(&a.body, names, members);
            if let Some(g) = &a.guard {
                refs_expr(g, names, members);
            }
        }),
        ExprKind::If { cond, then, else_ } => {
            refs_expr(cond, names, members);
            refs_expr(then, names, members);
            if let Some(e) = else_ {
                refs_expr(e, names, members);
            }
        }
        ExprKind::IfLet { value, then, else_, .. } => {
            refs_expr(value, names, members);
            refs_expr(then, names, members);
            if let Some(e) = else_ {
                refs_expr(e, names, members);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            refs_expr(scrutinee, names, members);
            arms.iter().for_each(|a| {
                refs_expr(&a.body, names, members);
                if let Some(g) = &a.guard {
                    refs_expr(g, names, members);
                }
            });
        }
        ExprKind::Block(stmts) => stmts.iter().for_each(|s| refs_stmt(s, names, members)),
        ExprKind::Str(parts) | ExprKind::Tagged { parts, .. } => parts.iter().for_each(|p| {
            if let StrPart::Hole { expr, .. } = p {
                refs_expr(expr, names, members);
            }
        }),
        _ => {}
    }
}

fn refs_stmt(s: &Stmt, names: &mut Vec<String>, members: &mut Vec<String>) {
    match s {
        Stmt::Let { value, else_, .. } => {
            refs_expr(value, names, members);
            if let Some(e) = else_ {
                refs_expr(e, names, members);
            }
        }
        Stmt::Fns { fns, .. } => fns.iter().for_each(|f| refs_expr(&f.body, names, members)),
        Stmt::Const { value, .. } => refs_expr(value, names, members),
        Stmt::Assign { target, value, .. } => {
            refs_expr(target, names, members);
            refs_expr(value, names, members);
        }
        Stmt::For { iter, body, .. } => {
            refs_expr(iter, names, members);
            refs_expr(body, names, members);
            members.push("next".into());
        }
        Stmt::While { cond, body, .. } => {
            refs_expr(cond, names, members);
            refs_expr(body, names, members);
        }
        Stmt::Return { value, guard, .. } => {
            if let Some(v) = value {
                refs_expr(v, names, members);
            }
            if let Some(g) = guard {
                refs_expr(g, names, members);
            }
        }
        Stmt::Next { guard, .. } | Stmt::Break { guard, .. } => {
            if let Some(g) = guard {
                refs_expr(g, names, members);
            }
        }
        Stmt::Fail { value, guard, .. } => {
            refs_expr(value, names, members);
            if let Some(g) = guard {
                refs_expr(g, names, members);
            }
        }
        Stmt::Expr(e) => refs_expr(e, names, members),
        _ => {}
    }
}

/// Tarjan's algorithm; components come out callees first.
fn tarjan(n: usize, edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct St<'e> {
        edges: &'e [Vec<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }
    fn visit(s: &mut St, v: usize) {
        s.index[v] = Some(s.next);
        s.low[v] = s.next;
        s.next += 1;
        s.stack.push(v);
        s.on[v] = true;
        for &w in &s.edges[v].clone() {
            if s.index[w].is_none() {
                visit(s, w);
                s.low[v] = s.low[v].min(s.low[w]);
            } else if s.on[w] {
                s.low[v] = s.low[v].min(s.index[w].unwrap());
            }
        }
        if s.low[v] == s.index[v].unwrap() {
            let mut comp = Vec::new();
            loop {
                let w = s.stack.pop().unwrap();
                s.on[w] = false;
                comp.push(w);
                if w == v {
                    break;
                }
            }
            comp.sort();
            s.out.push(comp);
        }
    }
    let mut s = St { edges, index: vec![None; n], low: vec![0; n], on: vec![false; n], stack: vec![], next: 0, out: vec![] };
    for v in 0..n {
        if s.index[v].is_none() {
            visit(&mut s, v);
        }
    }
    s.out
}

// ------------------------------------------------------------- exhaustiveness

/// A pattern reduced to what exhaustiveness needs.
#[derive(Clone, Debug)]
enum SPat {
    Wild,
    /// A constructor: a variant, `true`/`false`, a tuple, a list of a fixed
    /// length, or a literal (`Lit`).
    Ctor(String, Vec<SPat>),
    Lit,
    /// `[a, .., b]`: at least `before + after` items.
    SliceRest(Vec<SPat>, Vec<SPat>),
    Or(Vec<SPat>),
}

fn expand_or(p: &SPat) -> Vec<SPat> {
    match p {
        SPat::Or(alts) => alts.iter().flat_map(expand_or).collect(),
        other => vec![other.clone()],
    }
}

impl<'a> Checker<'a> {
    fn simplify(&self, p: &Pat) -> SPat {
        match &p.kind {
            PatKind::Wild | PatKind::Bind { .. } => SPat::Wild,
            PatKind::Unit => SPat::Ctor("()".into(), vec![]),
            PatKind::As(inner, _) => self.simplify(inner),
            PatKind::Or(alts) => SPat::Or(alts.iter().map(|a| self.simplify(a)).collect()),
            PatKind::Lit(e) => match &e.kind {
                ExprKind::Bool(b) => SPat::Ctor(b.to_string(), vec![]),
                _ => SPat::Lit,
            },
            PatKind::Tuple(items) => SPat::Ctor(format!("({})", items.len()), items.iter().map(|i| self.simplify(i)).collect()),
            PatKind::Variant { name, args, record } => {
                if let Some((fields, _)) = record {
                    // Record payloads: order the sub-patterns as declared.
                    let decl = self.enums.values().flat_map(|e| e.variants.iter()).find(|v| &v.name == name).and_then(|v| v.record.clone());
                    if let Some(decl) = decl {
                        let subs = decl.iter().map(|d| fields.iter().find(|(f, _)| f == d).map(|(_, p)| self.simplify(p)).unwrap_or(SPat::Wild)).collect();
                        return SPat::Ctor(name.clone(), subs);
                    }
                    return SPat::Wild;
                }
                SPat::Ctor(name.clone(), args.iter().map(|a| self.simplify(a)).collect())
            }
            PatKind::Struct { .. } => SPat::Wild,
            PatKind::Slice { before, rest, after } => {
                let b: Vec<SPat> = before.iter().map(|x| self.simplify(x)).collect();
                let a: Vec<SPat> = after.iter().map(|x| self.simplify(x)).collect();
                if rest.is_some() {
                    SPat::SliceRest(b, a)
                } else {
                    let mut all = b;
                    all.extend(a);
                    SPat::Ctor(format!("[{}]", all.len()), all)
                }
            }
        }
    }

    /// The constructors of a type and their argument types, or None when
    /// the type has too many to list (numbers, strings).
    fn ctors(&mut self, t: &Ty, column: &[SPat]) -> Option<Vec<(String, Vec<Ty>)>> {
        match t {
            Ty::Con(n, _) if n == "bool" => Some(vec![("true".into(), vec![]), ("false".into(), vec![])]),
            Ty::Tuple(items) if items.is_empty() => Some(vec![("()".into(), vec![])]),
            Ty::Tuple(items) => Some(vec![(format!("({})", items.len()), items.clone())]),
            Ty::Con(n, args) if n == "Vector" => {
                // Lengths 0..=L, where L+1 stands for "L+1 or more".
                let mut max = 0;
                for p in column {
                    match p {
                        SPat::Ctor(c, subs) if c.starts_with('[') => max = max.max(subs.len()),
                        SPat::SliceRest(b, a) => max = max.max(b.len() + a.len()),
                        _ => {}
                    }
                }
                Some((0..=max + 1).map(|k| (format!("[{k}]"), vec![args[0].clone(); k])).collect())
            }
            Ty::Con(n, args) if self.enums.contains_key(n) => {
                let info = &self.enums[n];
                let params = info.params.clone();
                let vs: Vec<(String, Vec<Type>)> = info.variants.iter().map(|v| (v.name.clone(), v.payload.clone())).collect();
                let map: HashMap<String, Ty> = params.into_iter().zip(args.iter().cloned()).collect();
                let span = 0..0;
                Some(vs.into_iter().map(|(name, ps)| (name, ps.iter().map(|p| self.conv_type(p, &map, &span)).collect())).collect())
            }
            _ => None,
        }
    }

    /// A value the rows don't match, written as a pattern, or None.
    fn missing(&mut self, rows: &[Vec<SPat>], tys: &[Ty]) -> Option<Vec<String>> {
        if tys.is_empty() {
            return if rows.is_empty() { Some(vec![]) } else { None };
        }
        let t = self.zonk(&tys[0]);
        let column: Vec<SPat> = rows.iter().map(|r| r[0].clone()).collect();
        let max_len = match &t {
            Ty::Con(n, _) if n == "Vector" => self.ctors(&t, &column).map(|c| c.len() - 1).unwrap_or(0),
            _ => 0,
        };
        match self.ctors(&t, &column) {
            Some(ctors) => {
                // Which constructors the arms name. Only when they name
                // every one is each checked in turn; otherwise the rows
                // with `_` first decide, and the witness is a constructor
                // no arm names. (Expanding `_` alone would never end on a
                // recursive type.)
                let used = |name: &str| {
                    column.iter().any(|p| match p {
                        SPat::Ctor(c, _) => c == name,
                        SPat::SliceRest(b, a) => name
                            .trim_matches(|c| c == '[' || c == ']')
                            .parse::<usize>()
                            .is_ok_and(|k| k >= b.len() + a.len()),
                        _ => false,
                    })
                };
                if !ctors.iter().all(|(n, _)| used(n)) {
                    let default: Vec<Vec<SPat>> = rows.iter().filter(|r| matches!(r[0], SPat::Wild)).map(|r| r[1..].to_vec()).collect();
                    let w = self.missing(&default, &tys[1..])?;
                    let (name, arg_tys) = ctors.iter().find(|(n, _)| !used(n)).unwrap();
                    let args = vec!["_".to_string(); arg_tys.len()];
                    let mut out = vec![self.show_ctor(&t, name, &args, max_len)];
                    out.extend(w);
                    return Some(out);
                }
                for (name, arg_tys) in ctors {
                    let arity = arg_tys.len();
                    let spec: Vec<Vec<SPat>> = rows.iter().filter_map(|r| specialize(r, &name, arity, max_len)).collect();
                    let mut sub_tys = arg_tys.clone();
                    sub_tys.extend_from_slice(&tys[1..]);
                    if let Some(w) = self.missing(&spec, &sub_tys) {
                        let (args, rest) = w.split_at(arity);
                        let mut out = vec![self.show_ctor(&t, &name, args, max_len)];
                        out.extend_from_slice(rest);
                        return Some(out);
                    }
                }
                None
            }
            None => {
                let default: Vec<Vec<SPat>> = rows.iter().filter(|r| matches!(r[0], SPat::Wild)).map(|r| r[1..].to_vec()).collect();
                let w = self.missing(&default, &tys[1..])?;
                let mut out = vec!["_".to_string()];
                out.extend(w);
                Some(out)
            }
        }
    }

    fn show_ctor(&self, t: &Ty, name: &str, args: &[String], max_len: usize) -> String {
        let wrap = |a: &String| if a.contains(' ') && !a.starts_with('(') && !a.starts_with('[') { format!("({a})") } else { a.clone() };
        match t {
            Ty::Con(n, _) if n == "bool" => name.to_string(),
            Ty::Tuple(_) => format!("({})", args.join(", ")),
            Ty::Con(n, _) if n == "Vector" => {
                let k: usize = name.trim_matches(|c| c == '[' || c == ']').parse().unwrap_or(0);
                if k > max_len || (k == max_len + 1) {
                    let mut items: Vec<String> = args.to_vec();
                    items.push("..".into());
                    format!("[{}]", items.join(", "))
                } else {
                    format!("[{}]", args.join(", "))
                }
            }
            Ty::Con(n, _) if n == "Option" || n == "Result" => {
                if args.is_empty() { name.to_string() } else { format!("{name} {}", args.iter().map(wrap).collect::<Vec<_>>().join(" ")) }
            }
            _ => {
                if args.is_empty() { format!(".{name}") } else { format!(".{name} {}", args.iter().map(wrap).collect::<Vec<_>>().join(" ")) }
            }
        }
    }
}

/// The rows that match constructor `name` (of `arity` arguments), with
/// its arguments in place of the first column.
fn specialize(row: &[SPat], name: &str, arity: usize, max_len: usize) -> Option<Vec<SPat>> {
    let mut out = match &row[0] {
        SPat::Wild => vec![SPat::Wild; arity],
        SPat::Ctor(c, subs) if c == name => subs.clone(),
        SPat::Ctor(..) | SPat::Lit => return None,
        SPat::SliceRest(before, after) => {
            let k: usize = name.trim_matches(|c| c == '[' || c == ']').parse().ok()?;
            let _ = max_len;
            if before.len() + after.len() > k {
                return None;
            }
            let mut v = before.clone();
            v.extend(std::iter::repeat_n(SPat::Wild, k - before.len() - after.len()));
            v.extend(after.iter().cloned());
            v
        }
        SPat::Or(_) => return None,
    };
    out.extend_from_slice(&row[1..]);
    Some(out)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}
