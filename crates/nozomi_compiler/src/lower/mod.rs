//! AST and checker types to the typed core (`core.rs`).
//!
//! - **Generics:** each function is copied once per set of argument types.
//! - **Borrow modes (D196):** a parameter without an annotation starts as a
//!   read-only borrow. When its body changes it, it becomes `&mut`; when its
//!   body moves it, it is taken by value. The whole program is lowered again
//!   until no mode changes.
//! - **Local functions** become top-level functions; what they capture is
//!   passed along as extra parameters, whose modes are inferred the same way.
//!
//! What this can't compile yet is an `unsupported` error, never wrong code.

mod expressions;
mod functions;
mod ownership;
mod patterns;
mod statements;
mod types;

use crate::ast::{
    self, Arm, BinOp, EnumDef, ExprKind, FnDef, Pat as APat, PatKind, Receiver, Span, StrPart, StructDef, TryLabel,
    Type, UnOp, VariantPayload,
};
use crate::check::{self, CheckError, Typed};
use crate::core::*;
use std::collections::{HashMap, HashSet};

type E<'a> = &'a ast::Expr;

const INTS: &[&str] = &["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "isize"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Mode {
    Read,
    Mut,
    Own,
}

type Key = (*const FnDef, Vec<Ty>, Ty);

#[derive(Clone)]
struct Var {
    ty: Ty,
    mutable: bool,
    /// Which parameter this is, if its mode is inferred, and whether it is a
    /// captured variable.
    param: Option<(usize, bool)>,
}

#[derive(Clone)]
enum Entry<'a> {
    Var(String),
    Fn(LocalFn<'a>),
}

#[derive(Clone)]
struct LocalFn<'a> {
    def: &'a FnDef,
    /// Captured variables, by their name in the core.
    captures: Vec<(String, String)>,
    /// The local functions its body can call.
    fns: Vec<(String, &'a FnDef)>,
}

/// The function being lowered.
#[derive(Default)]
struct Ctx<'a> {
    key: Option<Key>,
    scopes: Vec<HashMap<String, Entry<'a>>>,
    vars: HashMap<String, Var>,
    subst: Subst,
    ret: Vec<Ty>,
    self_name: Option<String>,
    /// Inside a `par for`: the variables from outside, which its threads
    /// share.
    shared: HashSet<String>,
}

#[derive(Default, Clone)]
struct Subst {
    vars: HashMap<u32, Ty>,
    params: HashMap<u32, Ty>,
}

struct Job<'a> {
    key: Key,
    name: String,
    def: &'a FnDef,
    params: Vec<Ty>,
    ret: Ty,
    subst: Subst,
    self_name: Option<String>,
    local: Option<LocalFn<'a>>,
}

/// An argument: source, or something already lowered.
#[derive(Clone)]
enum Arg<'a> {
    Ast(E<'a>),
    Core(Expr),
}
type Args<'a> = Vec<(Option<String>, Arg<'a>)>;

struct Lowerer<'a> {
    t: Typed<'a>,
    structs: HashMap<String, &'a StructDef>,
    enums: HashMap<String, &'a EnumDef>,
    consts: HashMap<String, E<'a>>,
    modes: HashMap<Key, Vec<Mode>>,
    changed: bool,
    errors: Vec<CheckError>,
    names: HashMap<Key, String>,
    jobs: Vec<Job<'a>>,
    types: Vec<Ty>,
    counter: usize,
    cx: Ctx<'a>,
}

/// Lower a checked file. The checker must have found no errors.
pub fn lower<'a>(file: &'a ast::File, typed: Typed<'a>) -> Result<Program, Vec<CheckError>> {
    let mut l = Lowerer {
        t: typed,
        structs: HashMap::new(),
        enums: HashMap::new(),
        consts: HashMap::new(),
        modes: HashMap::new(),
        changed: false,
        errors: Vec::new(),
        names: HashMap::new(),
        jobs: Vec::new(),
        types: Vec::new(),
        counter: 0,
        cx: Ctx::default(),
    };
    let mut main = None;
    let mut top_level = None;
    for item in &file.items {
        match item {
            ast::Stmt::Struct(s) => {
                l.structs.insert(s.name.clone(), s);
            }
            ast::Stmt::Enum(e) => {
                l.enums.insert(e.name.clone(), e);
            }
            ast::Stmt::Const { name, value, .. } => {
                l.consts.insert(name.clone(), value);
            }
            ast::Stmt::Fns { fns, .. } => main = fns.iter().find(|f| f.name == "main").or(main),
            ast::Stmt::Impl(_)
            | ast::Stmt::Trait(_)
            | ast::Stmt::Decl { .. }
            | ast::Stmt::Mod { .. }
            | ast::Stmt::Use { .. }
            | ast::Stmt::Val(_) => {}
            other => top_level = top_level.or(Some(stmt_span(other))),
        }
    }
    if let Some(span) = top_level {
        l.unsupported(&span, "a statement outside a function");
        return Err(l.errors);
    }
    let Some(main) = main else {
        l.error("no-main", &(0..0), "there is no `main` to build");
        return Err(l.errors);
    };
    loop {
        l.changed = false;
        l.errors.clear();
        l.names.clear();
        l.types.clear();
        l.counter = 0;
        let program = l.program(main);
        if !l.changed {
            l.errors.sort_by_key(|e| e.span.start);
            l.errors.dedup_by(|a, b| a.span == b.span && a.message == b.message);
            return if l.errors.is_empty() { Ok(program) } else { Err(l.errors) };
        }
    }
}

fn stmt_span(s: &ast::Stmt) -> Span {
    use ast::Stmt::*;
    match s {
        Let { span, .. }
        | Assign { span, .. }
        | For { span, .. }
        | While { span, .. }
        | Return { span, .. }
        | Next { span, .. }
        | Break { span, .. }
        | Fail { span, .. } => span.clone(),
        Expr(e) => e.span.clone(),
        _ => 0..0,
    }
}

fn ex(kind: Kind, ty: Ty, span: &Span) -> Expr {
    Expr { kind, ty, span: span.clone() }
}
fn unit(span: &Span) -> Expr {
    ex(Kind::Unit, Ty::Unit, span)
}
fn bx<T>(t: T) -> Box<T> {
    Box::new(t)
}
fn option(t: Ty) -> Ty {
    Ty::Option(bx(t))
}
fn vector(t: Ty) -> Ty {
    Ty::Vector(bx(t))
}
fn is_place(e: &Expr) -> bool {
    match &e.kind {
        Kind::Local(_) | Kind::Deref(_) => true,
        Kind::Field(b, ..) | Kind::Index(b, _) => is_place(b),
        _ => false,
    }
}
fn deref(e: Expr) -> Expr {
    let ty = match &e.ty {
        Ty::Ref(t) | Ty::RefMut(t) => (**t).clone(),
        _ => return e,
    };
    let span = e.span.clone();
    ex(Kind::Deref(bx(e)), ty, &span)
}
fn deref_all(mut e: Expr) -> Expr {
    while matches!(e.ty, Ty::Ref(_) | Ty::RefMut(_)) {
        e = deref(e);
    }
    e
}
/// The variable a place starts from, for messages.
fn root(e: &Expr) -> Option<&str> {
    match &e.kind {
        Kind::Local(n) => Some(n),
        Kind::Field(b, ..) | Kind::Index(b, _) | Kind::Deref(b) => root(b),
        _ => None,
    }
}
/// `count_12` was `count` in the source.
pub fn source_name(core: &str) -> &str {
    core.rsplit_once('_').map(|p| p.0).unwrap_or(core)
}

impl<'a> Lowerer<'a> {
    fn error(&mut self, code: &'static str, span: &Span, message: impl Into<String>) -> &mut CheckError {
        self.errors.push(CheckError {
            code,
            message: message.into(),
            span: span.clone(),
            label: None,
            notes: vec![],
            help: None,
        });
        self.errors.last_mut().unwrap()
    }
    fn unsupported(&mut self, span: &Span, what: &str) {
        let e = self.error("unsupported", span, format!("`nozomi build` can't compile {what} yet"));
        e.help = Some("`nozomi run` can still run this program".into());
    }
    fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("{}_{}", base.replace('.', "_"), self.counter)
    }

    // ------------------------------------------------------------- calls

    fn arg(&mut self, a: &Arg<'a>, want: Option<&Ty>) -> Expr {
        let x = match a {
            Arg::Ast(e) => self.expr(e, want),
            Arg::Core(x) => x.clone(),
        };
        match want {
            Some(w @ Ty::Fn(ps, ret)) if is_place(&x) => self.adapt_fn(x, w, ps, ret),
            _ => x,
        }
    }
    /// A function held in a variable, passed where `want` is needed: the
    /// variable is only borrowed, and its parameters are converted.
    fn adapt_fn(&mut self, f: Expr, want: &Ty, ps: &[Ty], ret: &Ty) -> Expr {
        if f.ty.strip() == want {
            return self.borrow(f);
        }
        let span = f.span.clone();
        let names: Vec<(String, Ty)> = ps.iter().map(|t| (self.fresh("arg"), t.clone())).collect();
        let mut args = Vec::new();
        for (n, t) in &names {
            self.cx.vars.insert(n.clone(), Var { ty: t.clone(), mutable: false, param: None });
            args.push((None, Arg::Core(self.local(n, &span))));
        }
        let b = self.call_value(f, args, &span);
        let b = self.own_as(b, ret);
        ex(Kind::Closure(names, bx(b)), want.clone(), &span)
    }
    fn arg_as(&mut self, a: &Arg<'a>, want: &Ty) -> Expr {
        match a {
            Arg::Ast(e) => self.tail(e, want),
            Arg::Core(x) => self.own_as(x.clone(), want),
        }
    }
    /// An argument's type, with the borrows it holds.
    fn arg_type(&mut self, a: &Arg<'a>) -> Ty {
        match a {
            Arg::Core(x) => x.ty.clone(),
            Arg::Ast(e) => {
                let t = self.type_of(e);
                if matches!(t, Ty::Vector(_) | Ty::Option(_) | Ty::Map(..) | Ty::Tuple(_))
                    && matches!(e.kind, ExprKind::Name(_))
                {
                    return self.expr(e, None).ty;
                }
                t
            }
        }
    }

    /// `f args`, where `f` may be a function, a method, a variant or a
    /// function value. With no arguments this is also how a plain name or
    /// field is read (D310). `site` is the expression whose type the
    /// checker recorded for the result; `hint` overrides it.
    fn apply(&mut self, f: E<'a>, args: Args<'a>, hint: Option<Ty>, site: E<'a>, want: Option<&Ty>) -> Expr {
        let span = &site.span;
        let result = |l: &mut Self| hint.clone().unwrap_or_else(|| l.type_of(site));
        match &f.kind {
            ExprKind::Name(n) => {
                match self.lookup(n) {
                    Some(Entry::Var(core)) => {
                        let x = self.local(&core, &f.span);
                        return if args.is_empty() { x } else { self.call_value(x, args, span) };
                    }
                    Some(Entry::Fn(lf)) => {
                        if args.is_empty() && !lf.def.unit_param {
                            return self.function_value(f, want);
                        }
                        let t = result(self);
                        return self.call_fn(lf.def, None, Some(&lf), None, args, Some(t), span);
                    }
                    None => {}
                }
                if let Some(def) = self.t.free_fns.get(n).copied() {
                    if args.is_empty() && !def.unit_param && !def.params.is_empty() {
                        return self.function_value(f, want);
                    }
                    let t = result(self);
                    return self.call_fn(def, None, None, None, args, Some(t), span);
                }
                if let Some(value) = self.consts.get(n).copied() {
                    let scopes = std::mem::replace(&mut self.cx.scopes, vec![HashMap::new()]);
                    let x = self.expr(value, None);
                    let x = self.take(x);
                    self.cx.scopes = scopes;
                    return x;
                }
                match n.as_str() {
                    "Some" | "None" | "Ok" | "Err" => {
                        let t = result(self);
                        self.variant(n, f, args, t, want, span)
                    }
                    "print" | "eprint" | "log" if !args.is_empty() => {
                        let name = match n.as_str() {
                            "print" => "print",
                            "eprint" => "eprint",
                            _ => "log",
                        };
                        let x = self.arg(&args[0].1, None);
                        let x = self.displayed(x);
                        ex(Kind::Std(name, vec![x]), Ty::Unit, span)
                    }
                    "drop" if !args.is_empty() => {
                        let x = self.arg(&args[0].1, None);
                        let x = self.take(x);
                        ex(Kind::Std("drop", vec![x]), Ty::Unit, span)
                    }
                    _ => self.function_value(f, want),
                }
            }
            ExprKind::Variant(n) => {
                let t = result(self);
                self.variant(n, f, args, t, want, span)
            }
            ExprKind::Field(base, name) => {
                if let ExprKind::Name(tn) = &base.kind {
                    let known = self.structs.contains_key(tn)
                        || self.enums.contains_key(tn)
                        || crate::builtins::is_builtin_type(tn)
                        || tn == "Self";
                    if self.lookup(tn).is_none() && known {
                        let tn = if tn == "Self" { self.cx.self_name.clone().unwrap_or_default() } else { tn.clone() };
                        let t = result(self);
                        return self.associated(&tn, name, f, args, t, want, span);
                    }
                }
                let recv = self.receiver(base, name);
                self.member(recv, name, f, args, hint, site, want)
            }
            ExprKind::Closure { params, body, .. } if !args.is_empty() => {
                // `x |> fun y -> …`: bind the arguments, then the body.
                let t = result(self);
                self.scoped(|l| {
                    let mut stmts = Vec::new();
                    for (p, (_, a)) in params.iter().zip(&args) {
                        let x = l.arg(a, None);
                        let value = l.borrow_place(x);
                        let pat = l.pat(p, &value.ty.clone());
                        stmts.push(Stmt::Let { pat, value, else_: None });
                    }
                    let b = l.expr(body, Some(&t));
                    let b = l.take(b);
                    let t = b.ty.clone();
                    ex(Kind::Block(stmts, Some(bx(b))), t, span)
                })
            }
            ExprKind::Function(arms) if !args.is_empty() => {
                let t = result(self);
                let x = self.arg(&args[0].1, None);
                let x = self.borrow_place(x);
                self.arms(x, arms, &t, span)
            }
            _ => {
                let x = self.expr(f, None);
                if args.is_empty() {
                    x
                } else {
                    self.call_value(x, args, span)
                }
            }
        }
    }

    fn call_value(&mut self, f: Expr, args: Args<'a>, span: &Span) -> Expr {
        let Ty::Fn(ps, ret) = f.ty.strip().clone() else {
            self.unsupported(span, "this call");
            return unit(span);
        };
        let xs = args.iter().zip(&ps).map(|((_, a), p)| self.arg_as(a, p)).collect();
        ex(Kind::CallValue(bx(deref_all(f)), xs), *ret, span)
    }

    fn variant(&mut self, name: &str, f: E<'a>, args: Args<'a>, ty: Ty, want: Option<&Ty>, span: &Span) -> Expr {
        if let Ty::Fn(..) = ty {
            return self.function_value(f, want);
        }
        // `Some x` where the context wants borrowed contents.
        let ty = match want {
            Some(w @ (Ty::Option(_) | Ty::Result(..))) if std::mem::discriminant(w) == std::mem::discriminant(&ty) => {
                w.clone()
            }
            _ => ty,
        };
        let Some(v) = self.variants(&ty).into_iter().find(|v| v.name == name) else {
            self.unsupported(span, "this variant");
            return unit(span);
        };
        let xs = args.iter().zip(&v.fields).map(|((_, a), f)| self.arg_as(a, &f.ty)).collect();
        ex(Kind::Variant(name.to_string(), xs), ty, span)
    }

    /// Call a function written in Nozomi.
    #[allow(clippy::too_many_arguments)]
    fn call_fn(
        &mut self,
        def: &'a FnDef,
        self_name: Option<String>,
        local: Option<&LocalFn<'a>>,
        recv: Option<Expr>,
        args: Args<'a>,
        hint: Option<Ty>,
        span: &Span,
    ) -> Expr {
        // Match arguments to parameters.
        let mut positional = args.iter().filter(|a| a.0.is_none()).map(|a| &a.1);
        let given: Vec<Option<Arg<'a>>> = def
            .params
            .iter()
            .map(|p| match &p.label {
                None => positional.next().cloned(),
                Some(l) => args.iter().find(|a| a.0.as_ref() == Some(l)).map(|a| a.1.clone()),
            })
            .collect();
        let sig = self.t.fns[&(def as *const _)].clone();
        let check::Ty::Fn(ps, _) = &sig else { unreachable!() };
        let mut actual = Vec::new();
        if let Some(r) = &recv {
            actual.push(r.ty.strip().clone());
        }
        let first = actual.len();
        for (i, g) in given.iter().enumerate() {
            actual.push(match g {
                Some(a) => self.arg_type(a),
                None => {
                    // A default: its type is the parameter's.
                    self.ty_with(&ps[first + i].ty, &Subst::default())
                }
            });
        }
        let captures: Vec<String> = local.map(|l| l.captures.iter().map(|c| c.1.clone()).collect()).unwrap_or_default();
        for c in &captures {
            actual.push(self.cx.vars[c].ty.strip().clone());
        }
        let (name, params, ret) = self.instance(def, self_name, local, actual, hint.as_ref());
        let mut tys = params.into_iter();
        let mut out = Vec::new();
        if let Some(r) = recv {
            let t = tys.next().unwrap();
            out.push(match t {
                Ty::RefMut(_) => self.borrow_mut(r),
                t => self.own_as(r, &t),
            });
        }
        for (g, p) in given.iter().zip(&def.params) {
            let t = tys.next().unwrap();
            out.push(match g {
                Some(a) if matches!(t, Ty::RefMut(_)) => {
                    let x = self.arg(a, None);
                    if !matches!(x.kind, Kind::RefMut(_)) {
                        let e =
                            self.error("missing-mut-borrow", &x.span, format!("`{}` changes this argument", def.name));
                        e.help = Some("say so at the call: write `&mut` before it (D256)".into());
                    }
                    x
                }
                Some(a) => match &t {
                    Ty::Ref(inner) => {
                        let x = self.arg(a, Some(inner));
                        self.borrow(x)
                    }
                    t => self.arg_as(a, t),
                },
                None => {
                    let d = p.default.as_ref().expect("the checker requires it");
                    let scopes = std::mem::replace(&mut self.cx.scopes, vec![HashMap::new()]);
                    let x = self.expr(d, Some(t.strip()));
                    let x = self.own_as(x, &t);
                    self.cx.scopes = scopes;
                    x
                }
            });
        }
        for c in &captures {
            let x = self.local(c, span);
            let t = tys.next().unwrap();
            out.push(match t {
                Ty::RefMut(_) => self.borrow_mut(x),
                t => self.own_as(x, &t),
            });
        }
        ex(Kind::Call(name, out), ret, span)
    }

    /// `Type.name args`
    #[allow(clippy::too_many_arguments)]
    fn associated(
        &mut self,
        tn: &str,
        name: &str,
        f: E<'a>,
        mut args: Args<'a>,
        ty: Ty,
        want: Option<&Ty>,
        span: &Span,
    ) -> Expr {
        let method = self.t.methods.get(tn).and_then(|ms| ms.iter().find(|(d, _)| d.name == name)).map(|m| m.0);
        if let Some(def) = method {
            if args.is_empty() && (!def.params.is_empty() || def.receiver.is_some()) {
                return self.function_value(f, want);
            }
            let recv = if def.receiver.is_some() { Some(self.arg(&args.remove(0).1, None)) } else { None };
            return self.call_fn(def, Some(tn.to_string()), None, recv, args, Some(ty), span);
        }
        if self.enums.get(tn).is_some_and(|e| e.variants.iter().any(|v| v.name == name)) {
            return self.variant(name, f, args, ty, want, span);
        }
        let int = INTS.contains(&tn);
        let float = matches!(tn, "f32" | "f64");
        let std = |kind| ex(kind, ty.clone(), span);
        match (tn, name) {
            ("Vector" | "List", "new") => return std(Kind::Vector(vec![])),
            ("Map", "new") => return self.core_map("new", vec![], ty, span),
            ("String", "new") => return std(Kind::Str(String::new())),
            ("Ptr", "null_mut") => return std(Kind::Std("ptr.null_mut", vec![])),
            ("Ptr", "null") => return std(Kind::Std("ptr.null", vec![])),
            ("Intrinsics", "entropy") => return std(Kind::Std("entropy", vec![])),
            ("Io", "read_line") => return std(Kind::Std("io.read_line", vec![])),
            (_, "MAX") if int => return std(Kind::Limit("MAX")),
            (_, "MIN") if int => return std(Kind::Limit("MIN")),
            (_, "PI") if float => return std(Kind::Limit("PI")),
            _ => {}
        }
        if args.is_empty() {
            return self.function_value(f, want);
        }
        let usize_ = Ty::Int("usize");
        match (tn, name) {
            ("Ptr", "from_mut" | "from_ref") => {
                let x = self.arg(&args[0].1, None);
                if name == "from_mut" {
                    let x = self.borrow_mut(x);
                    std(Kind::Std("ptr.from_mut", vec![x]))
                } else {
                    let x = self.borrow(x);
                    std(Kind::Std("ptr.from_ref", vec![x]))
                }
            }
            ("Intrinsics", "alloc") => {
                let n = self.arg_as(&args[0].1, &usize_);
                std(Kind::Std("alloc", vec![n]))
            }
            ("Intrinsics", "debug_check") => {
                let ok = self.scalar(match &args[0].1 {
                    Arg::Ast(e) => e,
                    _ => return unit(span),
                });
                std(Kind::Std("debug_check", vec![ok]))
            }
            ("Intrinsics", "free") => {
                let p = self.arg(&args[0].1, None);
                let t = p.ty.strip().clone();
                let (p, n) = (self.own_as(p, &t), self.arg_as(&args[1].1, &usize_));
                std(Kind::Std("free", vec![p, n]))
            }
            ("Intrinsics", "replace") => {
                let place = self.arg(&args[0].1, None);
                let (place, x) = (self.borrow_mut(place), self.arg_as(&args[1].1, &ty));
                std(Kind::Std("replace", vec![place, x]))
            }
            ("Intrinsics", "hash") => {
                let key = self.arg(&args[0].1, None);
                let (key, seed) = (self.borrow(key), self.arg_as(&args[1].1, &Ty::Int("u64")));
                std(Kind::Std("hash", vec![key, seed]))
            }
            ("Vector" | "List", "from") => {
                let x = self.arg(&args[0].1, Some(&ty));
                self.own_as(x, &ty)
            }
            ("Atomic", "new") => {
                let Ty::Atomic(t) = &ty else { return unit(span) };
                if !matches!(**t, Ty::Int(_) | Ty::Bool) {
                    self.unsupported(span, "an `Atomic` of anything but an integer or a `bool`");
                }
                let x = self.arg_as(&args[0].1, t);
                std(Kind::Std("atomic.new", vec![x]))
            }
            ("Vector" | "List", "filled") => {
                let Ty::Vector(t) = &ty else { return unit(span) };
                let (n, x) = (self.arg_as(&args[0].1, &usize_), self.arg_as(&args[1].1, t));
                std(Kind::Std("vector.filled", vec![n, x]))
            }
            ("Vector" | "List", "with_capacity") => {
                let n = self.arg_as(&args[0].1, &usize_);
                std(Kind::Std("vector.with_capacity", vec![n]))
            }
            ("String", "from") => {
                let x = self.arg(&args[0].1, None);
                let x = self.displayed(x);
                std(Kind::Format(vec![Part::Hole(x, None)]))
            }
            ("Fs", "read") => {
                let p = self.arg_as(&args[0].1, &Ty::Str.by_ref());
                std(Kind::Std("fs.read", vec![p]))
            }
            ("Fs", "write") => {
                let p = self.arg_as(&args[0].1, &Ty::Str.by_ref());
                let x = self.arg(&args[1].1, None);
                let x = self.displayed(x);
                let text = ex(Kind::Format(vec![Part::Hole(x, None)]), Ty::Str, span);
                std(Kind::Std("fs.write", vec![p, text]))
            }
            (_, "from" | "try_from") if int || float || tn == "char" => {
                let x = self.arg(&args[0].1, None);
                let t = x.ty.strip().clone();
                let x = self.own_as(x, &t);
                std(Kind::Std(
                    match (tn, name) {
                        ("char", "from") => "char.from",
                        ("char", _) => "char.try_from",
                        (_, "try_from") => "int.try_from",
                        _ if float => "float.from",
                        _ => "int.from",
                    },
                    vec![x],
                ))
            }
            // `String.trim`: a method, with its receiver first.
            _ => {
                let recv = self.arg(&args.remove(0).1, None);
                self.std_method(recv, name, args, ty, span)
            }
        }
    }

    /// A call of a method in `std/core/map.nz`.
    fn core_map(&mut self, name: &str, args: Vec<Expr>, ty: Ty, span: &Span) -> Expr {
        let core = crate::link::CORE_MAP;
        let as_core = |t: &Ty| match t.strip() {
            Ty::Map(k, v) => Ty::Named(core.into(), vec![(**k).clone(), (**v).clone()]),
            t => t.clone(),
        };
        let def = self.t.methods[core].iter().find(|(d, _)| d.name == name).expect("a method of the core Map").0;
        let mut actual: Vec<Ty> = args.iter().map(|a| a.ty.strip().clone()).collect();
        if let Some(map) = actual.first_mut() {
            *map = as_core(map);
        }
        let hint = as_core(&ty);
        let (name, params, _) = self.instance(def, Some(core.into()), None, actual, Some(&hint));
        let args = args
            .into_iter()
            .zip(params)
            .enumerate()
            .map(|(i, (a, p))| if i == 0 { a } else { self.own_as(a, &p) })
            .collect();
        ex(Kind::Call(name, args), ty, span)
    }
    /// The place of `m[k]`, which starts out empty or 0 (D267).
    fn map_entry(&mut self, m: Expr, key: Expr, v: &Ty, span: &Span) -> Expr {
        let start = ex(Kind::Std("default", vec![]), v.clone(), span);
        deref(self.core_map("entry", vec![m, key, start], Ty::RefMut(bx(v.clone())), span))
    }

    /// `m[k].push x` changes the entry of `k`, and makes one first when there
    /// is none (D267).
    fn receiver(&mut self, e: E<'a>, name: &str) -> Expr {
        if let ExprKind::Index(base, idx) = &e.kind {
            if check::changes_in_place(name) && matches!(self.type_of(base), Ty::Map(..)) {
                let m = self.expr(base, None);
                let Ty::Map(_, v) = m.ty.strip().clone() else { return unit(&e.span) };
                let key = self.expr(idx, None);
                let (m, key) = (self.borrow_mut(m), self.borrow(key));
                return self.map_entry(m, key, &v, &e.span);
            }
        }
        self.expr(e, None)
    }

    /// `recv.name args`
    #[allow(clippy::too_many_arguments)]
    fn member(
        &mut self,
        recv: Expr,
        name: &str,
        f: E<'a>,
        args: Args<'a>,
        hint: Option<Ty>,
        site: E<'a>,
        want: Option<&Ty>,
    ) -> Expr {
        let span = &site.span;
        let base = recv.ty.strip().clone();
        if let Ty::Tuple(ts) = &base {
            if let Some(t) = name.parse::<usize>().ok().and_then(|i| ts.get(i)) {
                return ex(Kind::Field(bx(deref_all(recv)), name.to_string(), false), t.clone(), &f.span);
            }
        }
        if let Ty::Named(n, _) = &base {
            if self.structs.contains_key(n) {
                let field =
                    self.variants(&base).into_iter().next().and_then(|v| v.fields.into_iter().find(|f| f.name == name));
                if let Some(fd) = field {
                    let x = ex(Kind::Field(bx(deref_all(recv)), name.to_string(), fd.boxed), fd.ty, &f.span);
                    return if args.is_empty() { x } else { self.call_value(x, args, span) };
                }
            }
            let mut def = self.t.methods.get(n).and_then(|ms| ms.iter().find(|(d, _)| d.name == name)).map(|m| m.0);
            if def.is_none() {
                for tr in self.t.impls.get(n).into_iter().flatten() {
                    def = def
                        .or_else(|| self.t.defaults.get(tr).and_then(|ds| ds.iter().find(|d| d.name == name)).copied());
                }
            }
            if let Some(def) = def {
                if args.is_empty() && !def.unit_param && def.params.iter().any(|p| p.default.is_none()) {
                    return self.function_value(f, want);
                }
                let t = hint.unwrap_or_else(|| self.type_of(site));
                return self.call_fn(def, Some(n.clone()), None, Some(recv), args, Some(t), span);
            }
        }
        let t = hint.unwrap_or_else(|| self.type_of(site));
        // Methods the standard library adds to a built-in type.
        let builtin = match &base {
            Ty::Vector(_) => Some("Vector"),
            Ty::Map(..) => Some("Map"),
            Ty::Str => Some("String"),
            Ty::Option(_) => Some("Option"),
            _ => None,
        };
        let def = builtin
            .and_then(|n| self.t.methods.get(n))
            .and_then(|ms| ms.iter().find(|(d, _)| d.name == name))
            .map(|m| m.0);
        if let Some(def) = def {
            if args.is_empty() && !def.unit_param && def.params.iter().any(|p| p.default.is_none()) {
                return self.function_value(f, want);
            }
            return self.call_fn(def, builtin.map(String::from), None, Some(recv), args, Some(t), span);
        }
        if args.is_empty() && matches!(t, Ty::Fn(..)) {
            return self.function_value(f, want);
        }
        self.std_method(recv, name, args, t, span)
    }

    // ------------------------------------------------------------- standard library stand-ins

    /// A method the Rust stand-ins provide. `ty` is the result type the
    /// checker found.
    fn std_method(&mut self, recv: Expr, name: &str, args: Args<'a>, ty: Ty, span: &Span) -> Expr {
        let base = recv.ty.strip().clone();
        let a = |i: usize| args[i].1.clone();
        let usize_ = Ty::Int("usize");
        let std = |n: &'static str, xs: Vec<Expr>, ty: Ty| ex(Kind::Std(n, xs), ty, span);
        if matches!(name, "clone" | "share") {
            let r = self.borrow(recv);
            return std("clone", vec![r], base);
        }
        match &base {
            Ty::Str => {
                // `r` reads, `m` changes, `c` is a char, `n` a usize.
                let (n, modes) = match name {
                    "len" => ("string.len", "r"),
                    "is_empty" => ("string.is_empty", "r"),
                    "lower" => ("string.lower", "r"),
                    "upper" => ("string.upper", "r"),
                    "trim" => ("string.trim", "r"),
                    "lines" => ("string.lines", "r"),
                    "words" => ("string.words", "r"),
                    "chars" => ("string.chars", "r"),
                    "bytes" => ("string.bytes", "r"),
                    "parse" => ("string.parse", "r"),
                    "push_str" => ("string.push_str", "mr"),
                    "push" => ("string.push", "mc"),
                    "contains" => ("string.contains", "rr"),
                    "starts_with" => ("string.starts_with", "rr"),
                    "ends_with" => ("string.ends_with", "rr"),
                    "split" => ("string.split", "rr"),
                    "replace" => ("string.replace", "rrr"),
                    "repeat" => ("string.repeat", "rn"),
                    "find" => ("string.find", "rr"),
                    _ => return self.no_std(name, span),
                };
                let mut xs = vec![if modes.starts_with('m') { self.borrow_mut(recv) } else { self.borrow(recv) }];
                for (i, m) in modes[1..].chars().enumerate() {
                    let t = match m {
                        'c' => Ty::Char,
                        'n' => usize_.clone(),
                        _ => Ty::Str.by_ref(),
                    };
                    xs.push(self.arg_as(&a(i), &t));
                }
                std(n, xs, ty)
            }
            Ty::Ptr(t, _) => {
                let n = match name {
                    "read" => "ptr.read",
                    "write" => "ptr.write",
                    "add" => "ptr.add",
                    "copy_from" => "ptr.copy_from",
                    "as_const" => "ptr.as_const",
                    "is_null" => "ptr.is_null",
                    _ => return self.no_std(name, span),
                };
                let mut xs = vec![self.own_as(recv, &base)];
                match name {
                    "write" => xs.push(self.arg_as(&a(0), t)),
                    "add" => xs.push(self.arg_as(&a(0), &usize_)),
                    "copy_from" => xs.extend([self.arg_as(&a(0), &base), self.arg_as(&a(1), &usize_)]),
                    _ => {}
                }
                std(n, xs, ty)
            }
            Ty::Atomic(t) => {
                let n = match name {
                    "load" => "atomic.load",
                    "store" => "atomic.store",
                    "swap" => "atomic.swap",
                    "fetch_add" => "atomic.fetch_add",
                    "fetch_sub" => "atomic.fetch_sub",
                    _ => return self.no_std(name, span),
                };
                let Some((_, Arg::Ast(ast::Expr { kind: ExprKind::Variant(order), .. }))) = args.last() else {
                    self.unsupported(span, "an atomic operation without its memory ordering, such as `.Relaxed`,");
                    return unit(span);
                };
                let mut xs = vec![self.borrow(recv)];
                if args.len() == 2 {
                    xs.push(self.arg_as(&a(0), t));
                }
                xs.push(ex(Kind::Ordering(order.clone()), Ty::Unit, span));
                std(n, xs, ty)
            }
            Ty::Vector(t) | Ty::Range(t) => self.vector_method(recv, (**t).clone(), name, args, ty, span),
            Ty::Map(k, v) => {
                let (k, v) = ((**k).clone(), (**v).clone());
                let seen = |l: &Self, t: &Ty| if l.is_copy(t) { t.clone() } else { t.clone().by_ref() };
                match name {
                    "len" | "is_empty" => {
                        let r = self.borrow(recv);
                        self.core_map(name, vec![r], ty, span)
                    }
                    "keys" | "values" => {
                        let t = seen(self, if name == "keys" { &k } else { &v });
                        let r = self.borrow(recv);
                        let copied = !matches!(t, Ty::Ref(_));
                        std(
                            match (name, copied) {
                                ("keys", true) => "map.keys_copied",
                                ("keys", _) => "map.keys",
                                (_, true) => "map.values_copied",
                                _ => "map.values",
                            },
                            vec![r],
                            vector(t),
                        )
                    }
                    "get" => {
                        let t = seen(self, &v);
                        let (r, key) = (self.borrow(recv), self.arg_as(&a(0), &k.by_ref()));
                        self.core_map("get", vec![r, key], option(t), span)
                    }
                    "contains_key" => {
                        let (r, key) = (self.borrow(recv), self.arg_as(&a(0), &k.by_ref()));
                        self.core_map("contains_key", vec![r, key], ty, span)
                    }
                    "remove" => {
                        let (r, key) = (self.borrow_mut(recv), self.arg_as(&a(0), &k.by_ref()));
                        self.core_map("remove", vec![r, key], option(v), span)
                    }
                    "insert" => {
                        let r = self.borrow_mut(recv);
                        let (key, x) = (self.arg_as(&a(0), &k), self.arg_as(&a(1), &v));
                        self.core_map("insert", vec![r, key, x], option(v), span)
                    }
                    _ => self.no_std(name, span),
                }
            }
            Ty::Int(_) | Ty::Float(_) | Ty::Char => {
                let n = match (&base, name) {
                    (Ty::Int(_), "abs") => "int.abs",
                    (Ty::Int(_), "pow") => "int.pow",
                    (Ty::Int(_), "min") => "int.min",
                    (Ty::Int(_), "max") => "int.max",
                    (Ty::Float(_), "sqrt") => "float.sqrt",
                    (Ty::Float(_), "abs") => "float.abs",
                    (Ty::Float(_), "floor") => "float.floor",
                    (Ty::Float(_), "ceil") => "float.ceil",
                    (Ty::Float(_), "round") => "float.round",
                    (Ty::Float(_), "ieee_eq") => "float.ieee_eq",
                    (Ty::Float(_), "min") => "float.min",
                    (Ty::Float(_), "max") => "float.max",
                    (Ty::Float(_), "total_cmp") => "float.total_cmp",
                    (Ty::Char, "is_digit") => "char.is_digit",
                    (Ty::Char, "is_alphabetic") => "char.is_alphabetic",
                    (Ty::Char, "is_whitespace") => "char.is_whitespace",
                    (Ty::Char, "is_uppercase") => "char.is_uppercase",
                    (Ty::Char, "is_lowercase") => "char.is_lowercase",
                    (Ty::Char, "to_digit") => "char.to_digit",
                    (Ty::Char, "lower") => "char.lower",
                    (Ty::Char, "upper") => "char.upper",
                    _ => return self.no_std(name, span),
                };
                let mut xs = vec![self.own_as(recv, &base)];
                let t = if n == "int.pow" { Ty::Int("u32") } else { base.clone() };
                for (_, x) in &args {
                    xs.push(self.arg_as(x, &t));
                }
                std(n, xs, ty)
            }
            Ty::Option(_) | Ty::Result(..) => {
                let (t, is_option) = match &base {
                    Ty::Option(t) | Ty::Result(t, _) => ((**t).clone(), matches!(base, Ty::Option(_))),
                    _ => unreachable!(),
                };
                match name {
                    "is_some" | "is_none" | "is_ok" | "is_err" => {
                        let r = self.borrow(recv);
                        let n = match name {
                            "is_some" => "option.is_some",
                            "is_none" => "option.is_none",
                            "is_ok" => "result.is_ok",
                            _ => "result.is_err",
                        };
                        std(n, vec![r], Ty::Bool)
                    }
                    "unwrap" => {
                        let r = self.own_as(recv, &base);
                        std(if is_option { "option.unwrap" } else { "result.unwrap" }, vec![r], t)
                    }
                    "expect" => {
                        let r = self.own_as(recv, &base);
                        let m = self.arg_as(&a(0), &Ty::Str.by_ref());
                        std(if is_option { "option.expect" } else { "result.expect" }, vec![r, m], t)
                    }
                    "unwrap_or" => {
                        let r = self.own_as(recv, &base);
                        let d = self.arg_as(&a(0), &t);
                        std(if is_option { "option.unwrap_or" } else { "result.unwrap_or" }, vec![r, d], t)
                    }
                    "unwrap_or_else" => {
                        let r = self.own_as(recv, &base);
                        let f = self.arg(&a(0), Some(&Ty::Fn(vec![], bx(t.clone()))));
                        std("option.unwrap_or_else", vec![r, f], t)
                    }
                    "map" | "map_err" => {
                        let r = self.own_as(recv, &base);
                        let (from, to) = match (&base, &ty) {
                            (Ty::Option(t), Ty::Option(u)) => (t, u),
                            (Ty::Result(_, t), Ty::Result(_, u)) if name == "map_err" => (t, u),
                            (Ty::Result(t, _), Ty::Result(u, _)) => (t, u),
                            _ => return self.no_std(name, span),
                        };
                        let f = self.arg(&a(0), Some(&Ty::Fn(vec![(**from).clone()], to.clone())));
                        let n = match name {
                            "map" if is_option => "option.map",
                            "map" => "result.map",
                            _ => "result.map_err",
                        };
                        std(n, vec![r, f], ty)
                    }
                    _ => self.no_std(name, span),
                }
            }
            _ => self.no_std(name, span),
        }
    }

    fn no_std(&mut self, name: &str, span: &Span) -> Expr {
        self.unsupported(span, &format!("the method `{name}` on this type"));
        unit(span)
    }

    fn vector_method(&mut self, recv: Expr, t: Ty, name: &str, args: Args<'a>, ty: Ty, span: &Span) -> Expr {
        let a = |i: usize| args[i].1.clone();
        let usize_ = Ty::Int("usize");
        let std = |n: &'static str, xs: Vec<Expr>, ty: Ty| ex(Kind::Std(n, xs), ty, span);
        let range = matches!(recv.ty.strip(), Ty::Range(_));
        match name {
            "iter" => return recv,
            "len" | "count" | "is_empty" if !range => {
                let r = self.borrow(recv);
                return std(if name == "is_empty" { "vector.is_empty" } else { "vector.len" }, vec![r], ty);
            }
            "push" | "insert" | "remove" | "pop" | "reverse" | "sort" | "extend" | "sort_by" => {
                let v = self.borrow_mut(recv);
                return match name {
                    "push" => {
                        let x = self.arg_as(&a(0), &t);
                        std("vector.push", vec![v, x], Ty::Unit)
                    }
                    "insert" => {
                        let (i, x) = (self.arg_as(&a(0), &usize_), self.arg_as(&a(1), &t));
                        std("vector.insert", vec![v, i, x], Ty::Unit)
                    }
                    "remove" => {
                        let i = self.arg_as(&a(0), &usize_);
                        std("vector.remove", vec![v, i], t)
                    }
                    "pop" => std("vector.pop", vec![v], option(t)),
                    "reverse" => std("vector.reverse", vec![v], Ty::Unit),
                    "sort" => std("vector.sort", vec![v], Ty::Unit),
                    "extend" => {
                        let x = self.arg_as(&a(0), &vector(t));
                        std("vector.extend", vec![v, x], Ty::Unit)
                    }
                    _ => {
                        let Ty::Fn(_, k) = self.arg_type(&a(0)) else { return self.no_std(name, span) };
                        let f = self.arg(&a(0), Some(&Ty::Fn(vec![t.by_ref()], k)));
                        std("vector.sort_by", vec![v, f], Ty::Unit)
                    }
                };
            }
            "contains" => {
                let v = self.borrow(recv);
                let x = self.arg_as(&a(0), &t.by_ref());
                return std("vector.contains", vec![v, x], Ty::Bool);
            }
            _ => {}
        }
        // The rest walk over the elements: copies of `Copy` values, the
        // elements of a temporary, or borrows. `take` and `skip` keep what
        // they are called on when it's a variable of this function.
        // DESIGN-Q: do `take` and `skip` consume a Vector variable? The docs
        // have them on iterators only.
        let keeps = matches!(name, "take" | "skip")
            && !self.is_copy(&t)
            && matches!(&recv.kind, Kind::Local(_))
            && matches!(recv.ty, Ty::Vector(_));
        let recv = if keeps { self.take(recv) } else { recv };
        let (items, elem) = self.items(recv, &t);
        let copy = self.is_copy(&elem);
        // Functions that keep the element see it by reference.
        let looked_at = if copy { elem.clone() } else { elem.clone().by_ref() };
        match name {
            "len" | "count" => std("items.count", vec![items], ty),
            "sum" => std("items.sum", vec![items], elem.strip().clone()),
            "max" | "min" => std(if name == "max" { "items.max" } else { "items.min" }, vec![items], option(elem)),
            "first" | "last" => {
                std(if name == "first" { "items.first" } else { "items.last" }, vec![items], option(elem))
            }
            "get" => {
                let i = self.arg_as(&a(0), &usize_);
                std("items.get", vec![items, i], option(elem))
            }
            "enumerate" => std("items.enumerate", vec![items], vector(Ty::Tuple(vec![usize_, elem]))),
            "take" | "skip" => {
                let n = self.arg_as(&a(0), &usize_);
                std(if name == "take" { "items.take" } else { "items.skip" }, vec![items, n], vector(elem))
            }
            "zip" => {
                let o = self.arg(&a(0), None);
                let (Ty::Vector(u) | Ty::Range(u)) = o.ty.strip().clone() else { return self.no_std(name, span) };
                let (other, oe) = self.items(o, &u);
                std("items.zip", vec![items, other], vector(Ty::Tuple(vec![elem, oe])))
            }
            "join" => {
                let sep = self.arg_as(&a(0), &Ty::Str.by_ref());
                std("items.join", vec![items, sep], Ty::Str)
            }
            "map" => {
                let Ty::Vector(u) = &ty else { return self.no_std(name, span) };
                let f = self.arg(&a(0), Some(&Ty::Fn(vec![elem], u.clone())));
                std("items.map", vec![items, f], ty)
            }
            "filter" | "find" => {
                let f = self.arg(&a(0), Some(&Ty::Fn(vec![looked_at], bx(Ty::Bool))));
                let n = match (name, copy) {
                    ("filter", true) => "items.filter_copied",
                    ("filter", false) => "items.filter",
                    (_, true) => "items.find_copied",
                    _ => "items.find",
                };
                std(n, vec![items, f], if name == "filter" { vector(elem) } else { option(elem) })
            }
            "any" | "all" => {
                let f = self.arg(&a(0), Some(&Ty::Fn(vec![elem], bx(Ty::Bool))));
                std(if name == "any" { "items.any" } else { "items.all" }, vec![items, f], Ty::Bool)
            }
            "fold" => {
                let init = self.arg_as(&a(0), &ty);
                let f = self.arg(&a(1), Some(&Ty::Fn(vec![ty.clone(), elem], bx(ty.clone()))));
                std("items.fold", vec![items, init, f], ty)
            }
            _ => self.no_std(name, span),
        }
    }

    /// An iterator over a Vector's or a Range's elements, and their type.
    fn items(&mut self, recv: Expr, t: &Ty) -> (Expr, Ty) {
        let span = recv.span.clone();
        if let Ty::Range(_) = recv.ty.strip() {
            let ty = recv.ty.strip().clone();
            let r = self.own_as(recv, &ty);
            return (ex(Kind::Std("items.range", vec![r]), vector(t.clone()), &span), t.clone());
        }
        let owned = !is_place(&recv) && matches!(recv.ty, Ty::Vector(_));
        if owned {
            return (ex(Kind::Std("items.owned", vec![recv]), vector(t.clone()), &span), t.clone());
        }
        let r = self.borrow(recv);
        if self.is_copy(t) {
            (ex(Kind::Std("items.copied", vec![r]), vector(t.clone()), &span), t.clone())
        } else {
            let e = t.clone().by_ref();
            (ex(Kind::Std("items.borrowed", vec![r]), vector(e.clone()), &span), e)
        }
    }
}

fn diverges(e: &Expr) -> bool {
    matches!(e.kind, Kind::Return(_) | Kind::Break | Kind::Next | Kind::Todo)
}

fn binds_names(p: &APat) -> bool {
    match &p.kind {
        PatKind::Bind { .. } | PatKind::As(..) => true,
        PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().any(binds_names),
        PatKind::Variant { args, record, .. } => {
            args.iter().any(binds_names) || record.iter().any(|(fs, _)| fs.iter().any(|f| binds_names(&f.1)))
        }
        PatKind::Struct { fields, .. } => fields.iter().any(|f| binds_names(&f.1)),
        PatKind::Slice { before, rest, after } => {
            matches!(rest, Some(Some(_))) || before.iter().chain(after).any(binds_names)
        }
        PatKind::Wild | PatKind::Lit(_) | PatKind::Unit => false,
    }
}

/// Split a pattern with `|` in it into one pattern per alternative, in the
/// order they are tried.
fn alternatives(p: &APat) -> Vec<APat> {
    let with = |kind| APat { kind, span: p.span.clone() };
    fn product(ps: &[APat]) -> Vec<Vec<APat>> {
        ps.iter().fold(vec![vec![]], |acc, p| {
            let alts = alternatives(p);
            acc.iter()
                .flat_map(|row| alts.iter().map(move |a| row.iter().cloned().chain([a.clone()]).collect()))
                .collect()
        })
    }
    fn fields(fs: &[(String, APat)]) -> Vec<Vec<(String, APat)>> {
        let pats: Vec<APat> = fs.iter().map(|f| f.1.clone()).collect();
        product(&pats).into_iter().map(|row| fs.iter().map(|f| f.0.clone()).zip(row).collect()).collect()
    }
    match &p.kind {
        PatKind::Or(ps) => ps.iter().flat_map(alternatives).collect(),
        PatKind::Tuple(ps) => product(ps).into_iter().map(|r| with(PatKind::Tuple(r))).collect(),
        PatKind::Variant { name, args, record: None } => product(args)
            .into_iter()
            .map(|r| with(PatKind::Variant { name: name.clone(), args: r, record: None }))
            .collect(),
        PatKind::Variant { name, record: Some((fs, open)), .. } => fields(fs)
            .into_iter()
            .map(|r| with(PatKind::Variant { name: name.clone(), args: vec![], record: Some((r, *open)) }))
            .collect(),
        PatKind::Struct { name, fields: fs, rest } => fields(fs)
            .into_iter()
            .map(|r| with(PatKind::Struct { name: name.clone(), fields: r, rest: *rest }))
            .collect(),
        PatKind::Slice { before, rest, after } => {
            let all: Vec<APat> = before.iter().chain(after).cloned().collect();
            product(&all)
                .into_iter()
                .map(|mut r| {
                    let after = r.split_off(before.len());
                    with(PatKind::Slice { before: r, rest: rest.clone(), after })
                })
                .collect()
        }
        PatKind::As(inner, n) => {
            alternatives(inner).into_iter().map(|i| with(PatKind::As(Box::new(i), n.clone()))).collect()
        }
        _ => vec![p.clone()],
    }
}

/// `[[fill]align][width][.precision][?|x]` (D315).
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub fill: char,
    pub align: Option<char>,
    pub width: usize,
    pub precision: Option<usize>,
    pub kind: Option<char>,
}

pub fn parse_spec(spec: &str) -> Option<Spec> {
    let mut chars: Vec<char> = spec.chars().collect();
    let kind = chars.last().copied().filter(|c| matches!(c, '?' | 'x'));
    if kind.is_some() {
        chars.pop();
    }
    let is_align = |c: Option<&char>| matches!(c, Some('<' | '>' | '^'));
    let (mut fill, mut align, mut i) = (' ', None, 0);
    if is_align(chars.get(1)) {
        (fill, align, i) = (chars[0], Some(chars[1]), 2);
    } else if is_align(chars.first()) {
        (align, i) = (Some(chars[0]), 1);
    }
    if align.is_none() && chars.get(i) == Some(&'0') && chars.len() > i + 1 {
        (fill, align, i) = ('0', Some('>'), i + 1);
    }
    let rest: String = chars[i..].iter().collect();
    let (width, precision) = match rest.split_once('.') {
        Some((w, p)) => (w.to_string(), Some(p.parse().ok()?)),
        None => (rest, None),
    };
    let width = if width.is_empty() { 0 } else { width.parse().ok()? };
    Some(Spec { fill, align, width, precision, kind })
}

/// `&T`, `&mut T` and `&T?`
fn holds_borrow(t: &Ty) -> bool {
    match t {
        Ty::Ref(_) | Ty::RefMut(_) => true,
        Ty::Option(t) => holds_borrow(t),
        _ => false,
    }
}
