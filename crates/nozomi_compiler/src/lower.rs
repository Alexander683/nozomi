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

    // ------------------------------------------------------------- types

    fn is_copy(&self, t: &Ty) -> bool {
        match t {
            Ty::Unit | Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float(_) | Ty::Range(_) | Ty::Ref(_) | Ty::Ptr(..) => {
                true
            }
            Ty::Option(t) => self.is_copy(t),
            Ty::Result(a, b) => self.is_copy(a) && self.is_copy(b),
            Ty::Tuple(ts) => ts.iter().all(|t| self.is_copy(t)),
            Ty::Named(n, _) => self.derives(n, "Copy"),
            _ => false,
        }
    }
    fn deriving(&self, name: &str) -> &[String] {
        match (self.structs.get(name), self.enums.get(name)) {
            (Some(s), _) => &s.deriving,
            (_, Some(e)) => &e.deriving,
            _ => &[],
        }
    }
    fn derives(&self, name: &str, tr: &str) -> bool {
        self.deriving(name).iter().any(|d| d == tr)
    }

    /// A checker type under the current type arguments.
    fn ty(&mut self, t: &check::Ty) -> Ty {
        let subst = std::mem::take(&mut self.cx.subst);
        let r = self.ty_with(t, &subst);
        self.cx.subst = subst;
        r
    }
    fn ty_with(&mut self, t: &check::Ty, s: &Subst) -> Ty {
        match t {
            check::Ty::Var(v) => s.vars.get(v).cloned().unwrap_or(Ty::Unit),
            check::Ty::Param(p) => s.params.get(p).cloned().unwrap_or(Ty::Unit),
            check::Ty::Error => Ty::Unit,
            check::Ty::Tuple(ts) if ts.is_empty() => Ty::Unit,
            check::Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.ty_with(t, s)).collect()),
            check::Ty::Fn(ps, r) => {
                let mut ps: Vec<Ty> = ps.iter().map(|p| self.ty_with(&p.ty, s)).collect();
                if ps == [Ty::Unit] {
                    ps.clear();
                }
                Ty::Fn(ps, bx(self.ty_with(r, s)))
            }
            check::Ty::Con(n, args) => {
                let args = args.iter().map(|a| self.ty_with(a, s)).collect();
                self.named(n, args)
            }
        }
    }
    fn named(&mut self, n: &str, args: Vec<Ty>) -> Ty {
        let mut a = args.clone().into_iter().map(bx);
        let mut next = || a.next().unwrap_or(bx(Ty::Unit));
        match n {
            "bool" => Ty::Bool,
            "char" => Ty::Char,
            "f32" => Ty::Float("f32"),
            "f64" => Ty::Float("f64"),
            "String" | "str" => Ty::Str,
            "Error" | "Io.Error" => Ty::Error,
            "Vector" | "Vec" | "List" => Ty::Vector(next()),
            "Map" => {
                self.named(crate::link::CORE_MAP, args);
                Ty::Map(next(), next())
            }
            "Range" => Ty::Range(next()),
            "Atomic" => Ty::Atomic(next()),
            "MutPtr" => Ty::Ptr(next(), true),
            "ConstPtr" => Ty::Ptr(next(), false),
            "Option" => Ty::Option(next()),
            "Result" => Ty::Result(next(), next()),
            "Box" => *next(),
            _ => {
                if let Some(i) = INTS.iter().find(|i| **i == n) {
                    return Ty::Int(i);
                }
                let t = Ty::Named(n.to_string(), args);
                if !self.types.contains(&t) {
                    self.types.push(t.clone());
                    // Find the types its fields use.
                    self.variants(&t);
                }
                t
            }
        }
    }
    /// A written type, for the fields of `Ty::Named`.
    fn written(&mut self, t: &Type, generics: &HashMap<String, Ty>) -> Ty {
        match t {
            Type::Path { segments, args } => {
                let n = segments.join(".");
                if let Some(t) = generics.get(&n) {
                    return t.clone();
                }
                let args = args.iter().map(|a| self.written(a, generics)).collect();
                if matches!(n.as_str(), "Rc" | "Arc") {
                    self.unsupported(&(0..0), "`Rc` and `Arc`");
                }
                self.named(&n, args)
            }
            Type::Ref { .. } => {
                self.unsupported(&(0..0), "a borrow stored in a struct or an enum");
                Ty::Unit
            }
            Type::Ptr { mutable, inner } => Ty::Ptr(bx(self.written(inner, generics)), *mutable),
            Type::Tuple(ts) if ts.is_empty() => Ty::Unit,
            Type::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.written(t, generics)).collect()),
            Type::Array { elem, .. } | Type::Slice(elem) => vector(self.written(elem, generics)),
            Type::Option(t) => option(self.written(t, generics)),
            Type::Fn { .. } | Type::Infer => {
                self.unsupported(&(0..0), "a function stored in a struct or an enum");
                Ty::Unit
            }
        }
    }
    /// The variants of an enum type, or a struct as one variant.
    fn variants(&mut self, t: &Ty) -> Vec<Variant> {
        let one = |name: &str, t: &Ty| Variant {
            name: name.into(),
            record: false,
            fields: vec![Field { name: "0".into(), ty: t.clone(), boxed: false }],
        };
        match t {
            Ty::Option(x) => {
                return vec![one("Some", x), Variant { name: "None".into(), record: false, fields: vec![] }]
            }
            Ty::Result(x, y) => return vec![one("Ok", x), one("Err", y)],
            _ => {}
        }
        let Ty::Named(n, args) = t else { return vec![] };
        let raw: Vec<(String, bool, Vec<(String, &'a Type)>)>;
        let generics: Vec<String>;
        if let Some(s) = self.structs.get(n) {
            let s: &'a StructDef = s;
            generics = s.generics.clone();
            raw = vec![(n.clone(), true, s.fields.iter().map(|(n, t)| (n.clone(), t)).collect())];
        } else if let Some(e) = self.enums.get(n) {
            let e: &'a EnumDef = e;
            generics = e.generics.clone();
            raw = e
                .variants
                .iter()
                .map(|v| match &v.payload {
                    VariantPayload::None => (v.name.clone(), false, vec![]),
                    VariantPayload::Tuple(ts) => {
                        (v.name.clone(), false, ts.iter().enumerate().map(|(i, t)| (i.to_string(), t)).collect())
                    }
                    VariantPayload::Record(fs) => {
                        (v.name.clone(), true, fs.iter().map(|(n, t)| (n.clone(), t)).collect())
                    }
                })
                .collect();
        } else {
            return vec![];
        }
        let map: HashMap<String, Ty> = generics.into_iter().zip(args.iter().cloned()).collect();
        raw.into_iter()
            .map(|(name, record, fields)| Variant {
                name,
                record,
                fields: fields
                    .into_iter()
                    .map(|(name, ft)| {
                        let ty = self.written(ft, &map);
                        let boxed = self.contains(&ty, n, &mut HashSet::new());
                        Field { name, ty, boxed }
                    })
                    .collect(),
            })
            .collect()
    }
    /// Does a value of type `t` hold a `target` inline?
    fn contains(&self, t: &Ty, target: &str, seen: &mut HashSet<String>) -> bool {
        match t {
            Ty::Option(t) => self.contains(t, target, seen),
            Ty::Result(a, b) => self.contains(a, target, seen) || self.contains(b, target, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.contains(t, target, seen)),
            Ty::Named(n, args) => {
                if n == target {
                    return true;
                }
                if !seen.insert(n.clone()) {
                    return false;
                }
                let mut fields: Vec<&Type> = Vec::new();
                if let Some(s) = self.structs.get(n) {
                    fields.extend(s.fields.iter().map(|f| &f.1));
                } else if let Some(e) = self.enums.get(n) {
                    for v in &e.variants {
                        match &v.payload {
                            VariantPayload::None => {}
                            VariantPayload::Tuple(ts) => fields.extend(ts),
                            VariantPayload::Record(fs) => fields.extend(fs.iter().map(|f| &f.1)),
                        }
                    }
                }
                args.iter().any(|a| self.contains(a, target, seen))
                    || fields.iter().any(|f| self.written_contains(f, target, seen))
            }
            _ => false,
        }
    }
    fn written_contains(&self, t: &Type, target: &str, seen: &mut HashSet<String>) -> bool {
        match t {
            Type::Path { segments, args } => {
                let n = segments.join(".");
                match n.as_str() {
                    "Vector" | "Vec" | "List" | "Map" => false,
                    "Option" | "Result" | "Box" => args.iter().any(|a| self.written_contains(a, target, seen)),
                    _ => {
                        self.contains(&Ty::Named(n, vec![]), target, seen)
                            || args.iter().any(|a| self.written_contains(a, target, seen))
                    }
                }
            }
            Type::Tuple(ts) => ts.iter().any(|t| self.written_contains(t, target, seen)),
            Type::Option(t) => self.written_contains(t, target, seen),
            _ => false,
        }
    }

    /// Learn type arguments by comparing a function's type with an actual one.
    fn learn(&self, scheme: &check::Ty, actual: &Ty, s: &mut Subst) {
        match (scheme, actual) {
            (check::Ty::Var(v), a) => {
                s.vars.entry(*v).or_insert_with(|| a.strip().clone());
            }
            (check::Ty::Param(p), a) => {
                s.params.entry(*p).or_insert_with(|| a.strip().clone());
            }
            (_, Ty::Ref(a) | Ty::RefMut(a)) => self.learn(scheme, a, s),
            (check::Ty::Con(_, args), a) => {
                let actual: Vec<&Ty> = match a {
                    Ty::Vector(t) | Ty::Range(t) | Ty::Option(t) | Ty::Ptr(t, _) => vec![t],
                    Ty::Map(a, b) | Ty::Result(a, b) => vec![a, b],
                    Ty::Named(_, ts) => ts.iter().collect(),
                    _ => vec![],
                };
                for (x, y) in args.iter().zip(actual) {
                    self.learn(x, y, s);
                }
            }
            (check::Ty::Tuple(xs), Ty::Tuple(ys)) => xs.iter().zip(ys).for_each(|(x, y)| self.learn(x, y, s)),
            (check::Ty::Fn(ps, r), Ty::Fn(qs, q)) => {
                ps.iter().zip(qs).for_each(|(p, q)| self.learn(&p.ty, q, s));
                self.learn(r, q, s);
            }
            _ => {}
        }
    }
    fn type_of(&mut self, e: E<'a>) -> Ty {
        match self.t.exprs.get(&(e as *const _)).cloned() {
            Some(t) => self.ty(&t),
            None => Ty::Unit,
        }
    }

    // ------------------------------------------------------------- copies, moves and borrows

    fn upgrade(&mut self, var: &str, mode: Mode) -> bool {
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

    /// Check that a place can be moved out of.
    fn need_own(&mut self, place: &Expr) {
        if let Some(n) = root(place).filter(|n| self.cx.shared.contains(*n)) {
            let name = source_name(n).to_string();
            let e =
                self.error("use-after-move", &place.span, format!("every item of this `par for` would move `{name}`"));
            e.help = Some("copy it with `.clone`".into());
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
        let in_vector = matches!(e.kind, Kind::Index(..));
        let name = root(place).map(source_name).unwrap_or("this").to_string();
        let err = self.error(
            "move-out-of-borrow",
            &place.span,
            if in_vector {
                format!("this would move an element out of `{name}`")
            } else {
                format!("`{name}` is borrowed here, so its value can't be moved")
            },
        );
        err.label = Some("an owned value is needed here".into());
        err.help = Some(if in_vector {
            "copy it with `.clone`".into()
        } else {
            "copy it with `.clone`, or take the value with `move` in the `match` or `for` that borrows it".into()
        });
    }

    /// Check that a place can be changed.
    fn need_mut(&mut self, place: &Expr) {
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
        match &place.kind {
            Kind::Local(n) => {
                let v = self.cx.vars[n].clone();
                if v.mutable {
                    return;
                }
                if matches!(v.param, Some((_, true))) && self.upgrade(n, Mode::Mut) {
                    return;
                }
                let name = source_name(n).to_string();
                let e = self.error("not-mutable", &place.span, format!("`{name}` can't be changed"));
                e.help = Some(format!("bind it with `let mut {name}`"));
            }
            Kind::Field(b, ..) | Kind::Index(b, _) => self.need_mut(b),
            Kind::Deref(b) => {
                if matches!(b.ty, Ty::RefMut(_)) {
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
    fn take(&mut self, e: Expr) -> Expr {
        if !is_place(&e) {
            return e;
        }
        let (ty, span) = (e.ty.clone(), e.span.clone());
        if self.is_copy(&ty) {
            return ex(Kind::Copy(bx(e)), ty, &span);
        }
        if matches!(ty, Ty::RefMut(_)) {
            return self.take(deref(e));
        }
        self.need_own(&e);
        ex(Kind::Move(bx(e)), ty, &span)
    }

    /// A value of exactly type `want`.
    fn own_as(&mut self, e: Expr, want: &Ty) -> Expr {
        if &e.ty == want || diverges(&e) {
            return self.take(e);
        }
        if let Ty::Ref(_) = want {
            return self.borrow(e);
        }
        if let Ty::RefMut(_) = want {
            return self.borrow_mut(e);
        }
        if matches!(e.ty, Ty::Ref(_) | Ty::RefMut(_)) {
            return self.own_as(deref(e), want);
        }
        // A deliberate `Range` where a Vector is wanted.
        if let (Ty::Range(_), Ty::Vector(_)) = (&e.ty, want) {
            let span = e.span.clone();
            let r = self.borrow(e);
            return ex(Kind::Std("range.to_vector", vec![r]), want.clone(), &span);
        }
        let err =
            self.error("move-out-of-borrow", &e.span, "this holds borrowed values, but owned ones are needed here");
        err.help = Some("copy them first, as in `.map (fun x -> x.clone)`".into());
        e
    }

    fn borrow(&mut self, e: Expr) -> Expr {
        let e = deref_all(e);
        let (ty, span) = (e.ty.clone().by_ref(), e.span.clone());
        ex(Kind::Ref(bx(e)), ty, &span)
    }
    fn borrow_mut(&mut self, e: Expr) -> Expr {
        let e = deref_all(e);
        self.need_mut(&e);
        let (ty, span) = (Ty::RefMut(bx(e.ty.clone())), e.span.clone());
        ex(Kind::RefMut(bx(e)), ty, &span)
    }
    /// What `match` and `for` do with a place (D275): borrow it, or copy a
    /// `Copy` value.
    fn borrow_place(&mut self, e: Expr) -> Expr {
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

    // ------------------------------------------------------------- program

    fn program(&mut self, main: &'a FnDef) -> Program {
        let sig = self.t.fns[&(main as *const _)].clone();
        let check::Ty::Fn(ps, _) = &sig else { unreachable!() };
        self.cx = Ctx { scopes: vec![HashMap::new()], ..Ctx::default() };
        let mut args = Vec::new();
        // An argument whose type nothing fixes is text, as in `nozomi run`.
        let text = |t: Ty| if t == Ty::Unit { Ty::Str } else { t };
        let tys: Vec<Ty> = ps.iter().map(|p| text(self.ty(&p.ty))).collect();
        for (p, ty) in main.params.iter().zip(&tys) {
            let default = p.default.as_ref().map(|d| {
                let e = self.expr(d, Some(ty));
                self.own_as(e, ty)
            });
            let name = p.label.clone().unwrap_or_else(|| crate::print::pat(&p.pat));
            args.push(MainArg { name, ty: ty.clone(), flag: p.label.is_some(), default });
        }
        let (name, _, _) = self.instance(main, None, None, tys, None);
        let mut p = Program { main: name, args, ..Program::default() };
        let mut glue: HashMap<Ty, [Option<String>; 2]> = HashMap::new();
        loop {
            while let Some(job) = self.jobs.pop() {
                let f = self.function(job);
                p.fns.push(f);
            }
            for ty in self.types.clone().into_iter().skip(glue.len()) {
                let of = ["Drop", "Clone"].map(|tr| self.trait_fn(&ty, tr));
                glue.insert(ty, of);
            }
            if self.jobs.is_empty() && glue.len() == self.types.len() {
                break;
            }
        }
        p.fns.reverse();
        let mut i = 0;
        while i < self.types.len() {
            let ty = self.types[i].clone();
            i += 1;
            let Ty::Named(n, _) = &ty else { continue };
            let vs = self.variants(&ty);
            let kind = if self.structs.contains_key(n) {
                TypeKind::Struct(vs.into_iter().next().unwrap().fields)
            } else if self.enums.contains_key(n) {
                TypeKind::Enum(vs)
            } else {
                self.unsupported(&(0..0), &format!("the type `{n}`"));
                continue;
            };
            let (copy, deriving) = (self.derives(n, "Copy"), self.deriving(n).to_vec());
            let [drop, clone] = glue.remove(&ty).unwrap_or_default();
            p.types.push(TypeDef { ty, copy, deriving, kind, drop, clone });
        }
        p
    }

    /// The one method of `impl Drop for …` or `impl Clone for …`.
    fn trait_fn(&mut self, ty: &Ty, tr: &str) -> Option<String> {
        let Ty::Named(n, _) = ty else { return None };
        let def = self.t.methods.get(n)?.iter().find(|m| m.1.as_deref() == Some(tr))?.0;
        Some(self.instance(def, Some(n.clone()), None, vec![ty.clone()], None).0)
    }

    /// The copy of `def` for these argument types: its name, the types its
    /// parameters are passed as, and its result.
    fn instance(
        &mut self,
        def: &'a FnDef,
        self_name: Option<String>,
        local: Option<&LocalFn<'a>>,
        actual: Vec<Ty>,
        hint: Option<&Ty>,
    ) -> (String, Vec<Ty>, Ty) {
        let sig = self.t.fns[&(def as *const _)].clone();
        let check::Ty::Fn(ps, r) = &sig else { unreachable!() };
        // A local function shares the type arguments of the function around it.
        let mut subst = if local.is_some() { self.cx.subst.clone() } else { Subst::default() };
        let mut actual: Vec<Ty> = actual.iter().map(|t| t.strip().clone()).collect();
        // `(key: &T -> K)`: the function is lent its arguments.
        let first = def.receiver.is_some() as usize;
        for (p, a) in def.params.iter().zip(actual.iter_mut().skip(first)) {
            if let (Some(Type::Fn { params, .. }), Ty::Fn(ps, _)) = (&p.ty, a) {
                for (t, p) in params.iter().zip(ps) {
                    if matches!(t, Type::Ref { mutable: false, .. }) && !matches!(p, Ty::Ref(_)) && !self.is_copy(p) {
                        *p = p.clone().by_ref();
                    }
                }
            }
        }
        for (p, a) in ps.iter().zip(&actual) {
            self.learn(&p.ty, a, &mut subst);
        }
        if let Some(h) = hint {
            self.learn(r, h, &mut subst);
        }
        let ret = self.ty_with(r, &subst);
        let key: Key = (def, actual.clone(), ret.clone());
        // `-> &Vector<Entry>` and `-> &Entry?` lend a part of a parameter.
        let ret = match (&def.ret, ret) {
            // `&Entry?`: maybe a borrowed one.
            (Some(Type::Ref { mutable: false, inner }), Ty::Option(t))
                if matches!(**inner, Type::Option(_)) && !self.is_copy(&t) =>
            {
                Ty::Option(bx(t.by_ref()))
            }
            (Some(Type::Ref { mutable: false, .. }), t) if !self.is_copy(&t) => t.by_ref(),
            (Some(Type::Option(inner)), Ty::Option(t))
                if matches!(**inner, Type::Ref { mutable: false, .. }) && !self.is_copy(&t) =>
            {
                Ty::Option(bx(t.by_ref()))
            }
            (Some(Type::Ref { mutable: true, .. }), t) => Ty::RefMut(bx(t)),
            (_, t) => t,
        };
        if holds_borrow(&ret)
            && def.receiver.is_none()
            && def.params.iter().filter(|p| matches!(p.ty, Some(Type::Ref { .. }))).count() != 1
        {
            self.unsupported(&def.span, "a function that returns a borrow of one of several parameters");
        }
        // How each parameter is passed: as written, or as inferred.
        let mut written: Vec<Option<Mode>> = Vec::new();
        if let Some(r) = def.receiver {
            written.push(Some(match r {
                Receiver::Ref => Mode::Read,
                Receiver::RefMut => Mode::Mut,
                Receiver::Value => Mode::Own,
            }));
        }
        for p in &def.params {
            written.push(p.ty.as_ref().map(|t| match t {
                Type::Ref { mutable: true, .. } => Mode::Mut,
                Type::Ref { .. } | Type::Slice(_) => Mode::Read,
                _ => Mode::Own,
            }));
        }
        if def.name == "main" {
            written.iter_mut().for_each(|w| *w = Some(Mode::Own));
        }
        let inferred = self.modes.entry(key.clone()).or_insert_with(|| vec![Mode::Read; actual.len()]).clone();
        let params: Vec<Ty> = actual
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mode = written.get(i).copied().flatten().unwrap_or(inferred[i]);
                match mode {
                    _ if matches!(t, Ty::Fn(..)) => t.clone().by_ref(),
                    Mode::Mut => Ty::RefMut(bx(t.clone())),
                    Mode::Read if !self.is_copy(t) => t.clone().by_ref(),
                    _ => t.clone(),
                }
            })
            .collect();
        if let Some(name) = self.names.get(&key) {
            return (name.clone(), params, ret);
        }
        let name = self.fresh(&def.name);
        self.names.insert(key.clone(), name.clone());
        self.jobs.push(Job {
            key,
            name: name.clone(),
            def,
            params: params.clone(),
            ret: ret.clone(),
            subst,
            self_name,
            local: local.cloned(),
        });
        (name, params, ret)
    }

    fn function(&mut self, job: Job<'a>) -> Function {
        let def = job.def;
        self.cx = Ctx {
            key: Some(job.key),
            scopes: vec![HashMap::new()],
            subst: job.subst,
            ret: vec![job.ret.clone()],
            self_name: job.self_name,
            ..Ctx::default()
        };
        let mut params = Vec::new();
        let mut stmts = Vec::new();
        let mut tys = job.params.iter().cloned();
        let mut i = 0;
        if def.receiver.is_some() {
            let ty = tys.next().unwrap();
            let name = self.declare("self", ty.clone(), false, None);
            params.push((name, ty));
            i = 1;
        }
        for p in &def.params {
            let ty = tys.next().unwrap();
            match &p.pat.kind {
                PatKind::Bind { name, mutable } => {
                    let inferred = p.ty.is_none() && def.name != "main";
                    // A parameter the body takes over may also be changed.
                    let owned = inferred && !self.is_copy(&ty) && !matches!(ty, Ty::Ref(_) | Ty::RefMut(_));
                    let name = self.declare(name, ty.clone(), *mutable || owned, inferred.then_some((i, false)));
                    params.push((name, ty));
                }
                _ => {
                    let name = self.fresh("param");
                    self.cx.vars.insert(
                        name.clone(),
                        Var { ty: ty.clone(), mutable: false, param: p.ty.is_none().then_some((i, false)) },
                    );
                    let e = ex(Kind::Local(name.clone()), ty.clone(), &p.pat.span);
                    let value = self.borrow_place(e);
                    let pat = self.pat(&p.pat, &value.ty.clone());
                    stmts.push(Stmt::Let { pat, value, else_: None });
                    params.push((name, ty));
                }
            }
            i += 1;
        }
        if let Some(l) = &job.local {
            for (source, core) in &l.captures {
                let ty = tys.next().unwrap();
                self.cx.vars.insert(core.clone(), Var { ty: ty.clone(), mutable: false, param: Some((i, true)) });
                self.cx.scopes[0].entry(source.clone()).or_insert(Entry::Var(core.clone()));
                params.push((core.clone(), ty));
                i += 1;
            }
            for (name, def) in &l.fns {
                let f = LocalFn { def, ..l.clone() };
                self.cx.scopes[0].insert(name.clone(), Entry::Fn(f));
            }
        }
        let ret = job.ret;
        let implicit_ok = matches!(&ret, Ty::Result(ok, _) if **ok == Ty::Unit)
            && crate::eval::fn_is_fallible(def)
            && self.type_of(&def.body) == Ty::Unit;
        let body = if implicit_ok {
            let b = self.tail(&def.body, &Ty::Unit);
            stmts.push(Stmt::Expr(b));
            let ok = ex(Kind::Variant("Ok".into(), vec![unit(&def.span)]), ret.clone(), &def.span);
            ex(Kind::Block(stmts, Some(bx(ok))), ret.clone(), &def.span)
        } else {
            let b = self.tail(&def.body, &ret);
            if stmts.is_empty() {
                b
            } else {
                ex(Kind::Block(stmts, Some(bx(b))), ret.clone(), &def.span)
            }
        };
        let lent = def
            .receiver
            .is_none()
            .then(|| def.params.iter().position(|p| matches!(p.ty, Some(Type::Ref { .. }))))
            .flatten();
        let lends = holds_borrow(&ret).then_some(lent.unwrap_or(0));
        Function { name: job.name, params, ret, body, span: def.span.clone(), lends }
    }

    fn declare(&mut self, name: &str, ty: Ty, mutable: bool, param: Option<(usize, bool)>) -> String {
        let core = self.fresh(name);
        self.cx.vars.insert(core.clone(), Var { ty, mutable, param });
        self.cx.scopes.last_mut().unwrap().insert(name.to_string(), Entry::Var(core.clone()));
        core
    }
    fn lookup(&self, name: &str) -> Option<Entry<'a>> {
        self.cx.scopes.iter().rev().find_map(|s| s.get(name)).cloned()
    }
    fn local(&self, core: &str, span: &Span) -> Expr {
        ex(Kind::Local(core.to_string()), self.cx.vars[core].ty.clone(), span)
    }
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.cx.scopes.push(HashMap::new());
        let r = f(self);
        self.cx.scopes.pop();
        r
    }

    // ------------------------------------------------------------- statements

    /// An expression whose value is a branch's or a body's result.
    fn tail(&mut self, e: E<'a>, want: &Ty) -> Expr {
        let x = match &e.kind {
            ExprKind::Block(stmts) => return self.block(stmts, want, &e.span),
            _ => self.expr(e, Some(want)),
        };
        if *want == Ty::Unit && x.ty != Ty::Unit {
            return ex(Kind::Block(vec![Stmt::Expr(self.discard(x))], None), Ty::Unit, &e.span);
        }
        self.own_as(x, want)
    }
    fn discard(&mut self, x: Expr) -> Expr {
        if is_place(&x) {
            self.borrow(x)
        } else {
            x
        }
    }

    fn block(&mut self, stmts: &'a [ast::Stmt], want: &Ty, span: &Span) -> Expr {
        self.scoped(|l| {
            let mut out = Vec::new();
            let mut tail = None;
            for (i, s) in stmts.iter().enumerate() {
                match s {
                    ast::Stmt::Expr(e) if i + 1 == stmts.len() => tail = Some(bx(l.tail(e, want))),
                    _ => l.stmt(s, &mut out),
                }
            }
            ex(Kind::Block(out, tail), want.clone(), span)
        })
    }

    fn guarded(&mut self, guard: &'a Option<ast::Expr>, body: Expr, out: &mut Vec<Stmt>) {
        let span = body.span.clone();
        out.push(Stmt::Expr(match guard {
            Some(g) => {
                let c = self.scalar(g);
                ex(Kind::If(bx(c), bx(body), None), Ty::Unit, &span)
            }
            None => body,
        }));
    }

    fn stmt(&mut self, s: &'a ast::Stmt, out: &mut Vec<Stmt>) {
        match s {
            ast::Stmt::Let { pat, value, else_, .. } => {
                let x = self.expr(value, None);
                let simple = matches!(pat.kind, PatKind::Bind { .. });
                let value = if simple {
                    self.take(x)
                } else {
                    match &value.kind {
                        ExprKind::Move(_) => self.take(x),
                        _ => self.borrow_place(x),
                    }
                };
                // The `else` can't see the names the pattern binds.
                let else_ = else_.as_ref().map(|e| self.tail(e, &Ty::Unit));
                let pat = self.pat(pat, &value.ty.clone());
                out.push(Stmt::Let { pat, value, else_ });
            }
            ast::Stmt::Fns { fns, .. } => self.local_fns(fns),
            ast::Stmt::Const { name, value, .. } => {
                let x = self.expr(value, None);
                let value = self.take(x);
                let ty = value.ty.clone();
                let core = self.declare(name, ty.clone(), false, None);
                out.push(Stmt::Let { pat: Pat::Bind(core, ty, false), value, else_: None });
            }
            ast::Stmt::Struct(_) | ast::Stmt::Enum(_) | ast::Stmt::Impl(_) | ast::Stmt::Trait(_) => {
                self.unsupported(&stmt_span(s), "a type or an impl inside a function");
            }
            ast::Stmt::Decl { .. } | ast::Stmt::Mod { .. } | ast::Stmt::Use { .. } | ast::Stmt::Val(_) => {}
            ast::Stmt::Assign { target, op, value, span } => self.assign(target, *op, value, span, out),
            ast::Stmt::For { par, pat, iter, body, .. } => self.for_loop(*par, pat, iter, body, out),
            ast::Stmt::While { cond, body, .. } => {
                let c = self.scalar(cond);
                let b = self.tail(body, &Ty::Unit);
                out.push(Stmt::While(c, b));
            }
            ast::Stmt::Return { value, guard, span } => {
                let ret = self.cx.ret.last().cloned().unwrap_or(Ty::Unit);
                let v = match value {
                    Some(v) => self.tail(v, &ret),
                    None => unit(span),
                };
                self.guarded(guard, ex(Kind::Return(bx(v)), Ty::Unit, span), out);
            }
            ast::Stmt::Fail { value, guard, span } => {
                let ret = self.cx.ret.last().cloned().unwrap_or(Ty::Unit);
                let Ty::Result(_, err) = &ret else { return self.unsupported(span, "this `fail`") };
                let v = self.tail(value, err);
                let r = ex(Kind::Variant("Err".into(), vec![v]), ret.clone(), span);
                self.guarded(guard, ex(Kind::Return(bx(r)), Ty::Unit, span), out);
            }
            ast::Stmt::Next { guard, span } => self.guarded(guard, ex(Kind::Next, Ty::Unit, span), out),
            ast::Stmt::Break { guard, span } => self.guarded(guard, ex(Kind::Break, Ty::Unit, span), out),
            ast::Stmt::Expr(e) => {
                let x = self.tail(e, &Ty::Unit);
                out.push(Stmt::Expr(x));
            }
        }
    }

    fn assign(&mut self, target: E<'a>, op: Option<BinOp>, value: E<'a>, span: &Span, out: &mut Vec<Stmt>) {
        if let ExprKind::Index(base, idx) = &target.kind {
            let m = self.expr(base, None);
            if let Ty::Map(k, v) = m.ty.strip().clone() {
                let x = self.tail(value, &v);
                let key = self.expr(idx, None);
                match op {
                    // `m[k] += v`: the owned key is only made when it's new (D267).
                    Some(op) => {
                        let (m, key) = (self.borrow_mut(m), self.borrow(key));
                        let entry = self.map_entry(m, key, &v, span);
                        out.push(Stmt::Update(entry, op, x, span.clone()));
                    }
                    None => {
                        let (m, key) = (self.borrow_mut(m), self.own_as(key, &k));
                        out.push(Stmt::Expr(self.core_map("insert", vec![m, key, x], option((*v).clone()), span)));
                    }
                }
                return;
            }
        }
        let t = self.expr(target, None);
        let place = deref_all(t);
        self.need_mut(&place);
        let x = self.tail(value, &place.ty.clone());
        out.push(match op {
            Some(op) => Stmt::Update(place, op, x, span.clone()),
            None => Stmt::Assign(place, x),
        });
    }

    fn for_loop(&mut self, par: bool, pat: &'a APat, iter: E<'a>, body: E<'a>, out: &mut Vec<Stmt>) {
        if let ExprKind::Range { start, end, inclusive } = &iter.kind {
            let (a, b) = (self.scalar(start), self.scalar(end));
            let elem = a.ty.clone();
            let iter = Iter::Range(a, b, *inclusive);
            let stmt = self.for_body(par, pat, &elem, iter, body);
            out.push(stmt);
            return;
        }
        let x = self.expr(iter, None);
        let in_place = matches!(pat.kind, PatKind::Bind { mutable: true, .. });
        let x = match &iter.kind {
            ExprKind::Move(_) => self.take(x),
            _ if in_place && is_place(&x) => self.borrow_mut(x),
            _ => self.borrow_place(x),
        };
        let wrap: fn(Ty) -> Ty = match &x.ty {
            Ty::Ref(_) => |t| t.by_ref(),
            Ty::RefMut(_) => |t| Ty::RefMut(Box::new(t)),
            _ => |t| t,
        };
        let (iter, elem) = match x.ty.strip().clone() {
            Ty::Vector(t) => (Iter::Items(x), wrap(*t)),
            Ty::Range(t) => (Iter::Items(x), *t),
            Ty::Map(k, v) => {
                let k = if matches!(x.ty, Ty::Map(..)) { *k } else { k.by_ref() };
                (Iter::Items(x), Ty::Tuple(vec![k, wrap(*v)]))
            }
            ref t @ Ty::Named(ref n, _) => {
                if par {
                    return self.unsupported(&iter.span, "a `par for` over your own iterator");
                }
                let Some((def, _)) =
                    self.t.methods.get(n).and_then(|ms| ms.iter().find(|(f, _)| f.name == "next")).cloned()
                else {
                    return self.unsupported(&iter.span, "this loop");
                };
                let x = self.own_as(x, t);
                let (name, _, ret) = self.instance(def, Some(n.clone()), None, vec![t.clone()], None);
                let Ty::Option(item) = ret else { return };
                (Iter::User(x, name), *item)
            }
            _ => return self.unsupported(&iter.span, "this loop"),
        };
        let stmt = self.for_body(par, pat, &elem, iter, body);
        out.push(stmt);
    }
    fn for_body(&mut self, par: bool, pat: &'a APat, elem: &Ty, iter: Iter, body: E<'a>) -> Stmt {
        let outside = if par {
            Some(std::mem::replace(&mut self.cx.shared, self.cx.vars.keys().cloned().collect()))
        } else {
            None
        };
        let stmt = self.scoped(|l| {
            let pat = l.pat(pat, elem);
            Stmt::For { par, pat, iter, body: l.tail(body, &Ty::Unit) }
        });
        if let Some(outside) = outside {
            self.cx.shared = outside;
        }
        stmt
    }

    /// Local functions: remember them with the variables they capture.
    fn local_fns(&mut self, fns: &'a [FnDef]) {
        let mut names = Vec::new();
        for f in fns {
            check::names_in(&f.body, &mut names);
            f.params.iter().filter_map(|p| p.default.as_ref()).for_each(|d| check::names_in(d, &mut names));
        }
        let mut captures: Vec<(String, String)> = Vec::new();
        let mut siblings: Vec<(String, &'a FnDef)> = Vec::new();
        for n in names {
            match self.lookup(&n) {
                Some(Entry::Var(core)) if !captures.iter().any(|c| c.1 == core) => captures.push((n, core)),
                Some(Entry::Fn(f)) if !siblings.iter().any(|s| s.0 == n) => {
                    // Calling it needs what it captured.
                    for c in f.captures {
                        if !captures.iter().any(|d| d.1 == c.1) {
                            captures.push(c);
                        }
                    }
                    siblings.push((n, f.def));
                }
                _ => {}
            }
        }
        for f in fns {
            siblings.retain(|s| s.0 != f.name);
            siblings.push((f.name.clone(), f));
        }
        for f in fns {
            let entry = Entry::Fn(LocalFn { def: f, captures: captures.clone(), fns: siblings.clone() });
            self.cx.scopes.last_mut().unwrap().insert(f.name.clone(), entry);
        }
    }

    // ------------------------------------------------------------- patterns

    /// Lower a pattern against a value of type `ty` and declare its names.
    fn pat(&mut self, p: &APat, ty: &Ty) -> Pat {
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
    fn part(&mut self, p: &APat, field: Ty, through: fn(Ty) -> Ty) -> Pat {
        match &field {
            Ty::Ref(_) => Pat::Deref(false, bx(self.pat(p, &field))),
            Ty::RefMut(_) => Pat::Deref(true, bx(self.pat(p, &field))),
            _ => self.pat(p, &through(field)),
        }
    }
    fn struct_pat(&mut self, fields: &[(String, APat)], base: &Ty, through: fn(Ty) -> Ty) -> Pat {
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
    fn bind(&mut self, name: &str, mutable: bool, ty: &Ty) -> Pat {
        // A `Copy` value seen through a shared borrow is copied (D276).
        let (ty, copy) = match ty {
            Ty::Ref(t) if self.is_copy(t) => ((**t).clone(), true),
            t => (t.clone(), false),
        };
        let core = self.declare(name, ty.clone(), mutable, None);
        Pat::Bind(core, ty, copy)
    }

    fn arms(&mut self, subject: Expr, arms: &'a [Arm], want: &Ty, span: &Span) -> Expr {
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
    // ------------------------------------------------------------- expressions

    /// A number, a bool or a char, by value.
    fn scalar(&mut self, e: E<'a>) -> Expr {
        let x = self.expr(e, None);
        let t = x.ty.strip().clone();
        self.own_as(x, &t)
    }

    /// Lower an expression. The result is a place (not read yet) or a value.
    /// `want` guides closures and branches; it isn't enforced here.
    fn expr(&mut self, e: E<'a>, want: Option<&Ty>) -> Expr {
        let span = &e.span;
        match &e.kind {
            ExprKind::Unit => unit(span),
            ExprKind::Bool(b) => ex(Kind::Bool(*b), Ty::Bool, span),
            ExprKind::Int(n) => ex(Kind::Int(*n), self.type_of(e), span),
            ExprKind::Float(f) => {
                let ty = match self.type_of(e) {
                    Ty::Unit => Ty::Float("f64"),
                    t => t,
                };
                ex(Kind::Float(*f), ty, span)
            }
            ExprKind::Char(c) => ex(Kind::Char(*c), Ty::Char, span),
            ExprKind::Str(parts) => self.string(parts, span),
            ExprKind::Bytes(b) => {
                let items = b.iter().map(|b| ex(Kind::Int(*b as i128), Ty::Int("u8"), span)).collect();
                ex(Kind::Vector(items), vector(Ty::Int("u8")), span)
            }
            ExprKind::Tagged { .. } => {
                self.unsupported(span, "a tagged string");
                unit(span)
            }
            ExprKind::Await(_) => {
                self.unsupported(span, "`await`");
                unit(span)
            }
            ExprKind::Name(_) | ExprKind::Variant(_) | ExprKind::Field(..) => self.apply(e, vec![], None, e, want),
            ExprKind::Call(f, args) => {
                let args = args.iter().map(|a| (a.label.clone(), Arg::Ast(&a.value))).collect();
                self.apply(f, args, None, e, want)
            }
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, e, want),
            ExprKind::Unary(op, a) => match op {
                UnOp::Neg => {
                    if let ExprKind::Int(n) = &a.kind {
                        return ex(Kind::Int(-*n), self.type_of(a), span);
                    }
                    let x = self.scalar(a);
                    let t = x.ty.clone();
                    ex(Kind::Neg(bx(x)), t, span)
                }
                UnOp::Not => {
                    let x = self.scalar(a);
                    let t = x.ty.clone();
                    ex(Kind::Not(bx(x)), t, span)
                }
                UnOp::Deref => {
                    let x = self.expr(a, None);
                    if let Ty::Ptr(t, mutable) = x.ty.strip().clone() {
                        let x = self.own_as(x, &Ty::Ptr(t.clone(), mutable));
                        let ty = if mutable { Ty::RefMut(t) } else { Ty::Ref(t) };
                        return deref(ex(
                            Kind::Std(if mutable { "ptr.place_mut" } else { "ptr.place" }, vec![x]),
                            ty,
                            span,
                        ));
                    }
                    deref(x)
                }
            },
            ExprKind::Ref { mutable, expr } => {
                let x = self.expr(expr, None);
                if *mutable {
                    self.borrow_mut(x)
                } else {
                    self.borrow(x)
                }
            }
            ExprKind::Unsafe(x) => self.expr(x, want),
            ExprKind::Move(x) => {
                let x = self.expr(x, None);
                let x = if matches!(x.ty, Ty::Ref(_) | Ty::RefMut(_)) { deref_all(x) } else { x };
                self.take(x)
            }
            ExprKind::Index(base, idx) => {
                let b = self.expr(base, None);
                let b = deref_all(b);
                let i = self.scalar(idx);
                let Ty::Vector(t) = b.ty.clone() else {
                    self.unsupported(span, "this index");
                    return unit(span);
                };
                if let Ty::Range(_) = i.ty {
                    if !self.is_copy(&t) {
                        self.unsupported(span, "a slice of values that can't be copied");
                    }
                    let b = self.borrow(b);
                    return ex(Kind::Std("vector.slice", vec![b, i]), Ty::Vector(t), span);
                }
                if is_place(&b) {
                    return ex(Kind::Index(bx(b), bx(i)), *t, span);
                }
                // An element of a temporary.
                ex(Kind::Std("vector.remove", vec![self.temp_mut(b), i]), *t, span)
            }
            ExprKind::Tuple(items) => {
                let xs: Vec<Expr> = items
                    .iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let w = match want {
                            Some(Ty::Tuple(ts)) => ts.get(i).cloned(),
                            _ => None,
                        };
                        let y = self.expr(x, w.as_ref());
                        match w {
                            Some(w) => self.own_as(y, &w),
                            None => self.take(y),
                        }
                    })
                    .collect();
                let ty = Ty::Tuple(xs.iter().map(|x| x.ty.clone()).collect());
                ex(Kind::Tuple(xs), ty, span)
            }
            ExprKind::Array(items) => {
                let elem = match want {
                    Some(Ty::Vector(t)) => (**t).clone(),
                    _ => match self.type_of(e) {
                        Ty::Vector(t) => *t,
                        _ => Ty::Unit,
                    },
                };
                let xs = items.iter().map(|i| self.tail(i, &elem)).collect();
                ex(Kind::Vector(xs), vector(elem), span)
            }
            ExprKind::Struct { name, fields } => {
                let ty = self.type_of(e);
                let vs = self.variants(&ty);
                let variant = name[0].strip_prefix('.');
                let Some(def) = vs.into_iter().find(|v| variant.is_none_or(|n| v.name == n)) else { return unit(span) };
                let mut out = Vec::new();
                for (f, fe) in fields {
                    let Some(fd) = def.fields.iter().find(|d| d.name == *f) else { continue };
                    let x = self.tail(fe, &fd.ty);
                    out.push((f.clone(), x));
                }
                if variant.is_none() {
                    return ex(Kind::Struct(out), ty, span);
                }
                // Evaluate in the order written, store in the order declared.
                let mut stmts = Vec::new();
                let mut names = HashMap::new();
                for (f, x) in out {
                    let n = self.fresh("field");
                    self.cx.vars.insert(n.clone(), Var { ty: x.ty.clone(), mutable: false, param: None });
                    stmts.push(Stmt::Let { pat: Pat::Bind(n.clone(), x.ty.clone(), false), value: x, else_: None });
                    names.insert(f, n);
                }
                let mut payload = Vec::new();
                for f in &def.fields {
                    let Some(n) = names.get(&f.name) else {
                        self.error("type-mismatch", span, format!("the field `{}` is missing", f.name));
                        return unit(span);
                    };
                    let p = self.local(n, span);
                    payload.push(self.take(p));
                }
                let v = ex(Kind::Variant(def.name.clone(), payload), ty.clone(), span);
                ex(Kind::Block(stmts, Some(bx(v))), ty, span)
            }
            ExprKind::RecordUpdate { base, fields } => {
                let b = self.expr(base, None);
                let ty = b.ty.strip().clone();
                let b = self.own_as(b, &ty);
                let def = self.variants(&ty).into_iter().next();
                let mut out = Vec::new();
                for (f, fe) in fields {
                    let Some(fd) = def.as_ref().and_then(|d| d.fields.iter().find(|d| d.name == *f)) else { continue };
                    let x = self.tail(fe, &fd.ty);
                    out.push((f.clone(), x));
                }
                ex(Kind::Update(bx(b), out), ty, span)
            }
            ExprKind::Closure { params, body, .. } => self.closure(e, want, |l, ps, ret| {
                let mut stmts = Vec::new();
                for (p, x) in params.iter().zip(ps) {
                    let value = l.take(x);
                    let pat = l.pat(p, &value.ty.clone());
                    stmts.push(Stmt::Let { pat, value, else_: None });
                }
                let b = l.tail(body, ret);
                ex(Kind::Block(stmts, Some(bx(b))), ret.clone(), &body.span)
            }),
            ExprKind::Function(arms) => self.closure(e, want, |l, mut ps, ret| {
                let subject = l.take(ps.remove(0));
                l.arms(subject, arms, ret, span)
            }),
            ExprKind::OpRef(op) => self.closure(e, want, |l, mut ps, _| {
                let b = ps.remove(1);
                let a = ps.remove(0);
                l.operate(*op, a, b, span)
            }),
            ExprKind::If { cond, then, else_ } => {
                let ty = self.branch_type(e, want);
                let c = self.scalar(cond);
                let t = self.tail(then, &ty);
                let el = else_.as_ref().map(|x| bx(self.tail(x, &ty)));
                ex(Kind::If(bx(c), bx(t), el), ty, span)
            }
            ExprKind::IfLet { pat, value, then, else_ } => {
                let ty = self.branch_type(e, want);
                let subject = self.subject(value);
                let mut arms = Vec::new();
                for p in alternatives(pat) {
                    let sty = subject.ty.clone();
                    arms.push(self.scoped(|l| {
                        let pat = l.pat(&p, &sty);
                        crate::core::Arm { pat, guard: None, body: l.tail(then, &ty) }
                    }));
                }
                let body = match else_ {
                    Some(x) => self.tail(x, &ty),
                    None => unit(span),
                };
                arms.push(crate::core::Arm { pat: Pat::Wild, guard: None, body });
                ex(Kind::Match(bx(subject), arms), ty, span)
            }
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.branch_type(e, want);
                let subject = self.subject(scrutinee);
                self.arms(subject, arms, &ty, span)
            }
            ExprKind::Block(stmts) => {
                let ty = self.branch_type(e, want);
                self.block(stmts, &ty, span)
            }
            ExprKind::Try { expr, label } => {
                let x = self.expr(expr, None);
                self.try_(x, label.as_ref(), span)
            }
            ExprKind::Range { start, end, inclusive } => {
                let (a, b) = (self.scalar(start), self.scalar(end));
                let t = a.ty.clone();
                ex(Kind::Range(bx(a), bx(b), *inclusive), Ty::Range(bx(t)), span)
            }
            ExprKind::Todo => ex(Kind::Todo, want.cloned().unwrap_or(Ty::Unit), span),
        }
    }

    fn branch_type(&mut self, e: E<'a>, want: Option<&Ty>) -> Ty {
        match want {
            Some(t) => t.clone(),
            None => self.type_of(e),
        }
    }

    /// The value of a `match`: a place is borrowed, `&mut` and `move` do as
    /// they say (D275).
    fn subject(&mut self, e: E<'a>) -> Expr {
        if let ExprKind::Tuple(items) = &e.kind {
            let xs: Vec<Expr> = items.iter().map(|i| self.subject(i)).collect();
            let ty = Ty::Tuple(xs.iter().map(|x| x.ty.clone()).collect());
            return ex(Kind::Tuple(xs), ty, &e.span);
        }
        let x = self.expr(e, None);
        self.borrow_place(x)
    }

    fn temp_mut(&mut self, e: Expr) -> Expr {
        let (ty, span) = (Ty::RefMut(bx(e.ty.clone())), e.span.clone());
        ex(Kind::RefMut(bx(e)), ty, &span)
    }

    fn string(&mut self, parts: &'a [StrPart], span: &Span) -> Expr {
        match parts {
            [] => return ex(Kind::Str(String::new()), Ty::Str, span),
            [StrPart::Text(s)] => return ex(Kind::Str(s.clone()), Ty::Str, span),
            _ => {}
        }
        let mut out = Vec::new();
        for p in parts {
            match p {
                StrPart::Text(s) => out.push(Part::Text(s.clone())),
                StrPart::Hole { expr, spec } => {
                    let x = self.expr(expr, None);
                    let x = if spec.as_deref().is_some_and(|s| s.ends_with('?')) {
                        self.borrow(x)
                    } else {
                        self.displayed(x)
                    };
                    if let Some(s) = spec {
                        if parse_spec(s).is_none() {
                            self.error("format-spec", &expr.span, format!("`{s}` is not a format spec"));
                        }
                    }
                    out.push(Part::Hole(x, spec.clone()));
                }
            }
        }
        ex(Kind::Format(out), Ty::Str, span)
    }

    /// A borrow of something with a built-in text form: a type with its own
    /// `Display` is turned into a string first.
    fn displayed(&mut self, x: Expr) -> Expr {
        if let Ty::Named(n, _) = x.ty.strip().clone() {
            let def = self
                .t
                .methods
                .get(&n)
                .and_then(|ms| ms.iter().find(|(f, tr)| f.name == "fmt" && tr.as_deref() == Some("Display")))
                .map(|m| m.0);
            if let Some(def) = def {
                let span = x.span.clone();
                let t = x.ty.strip().clone();
                let (name, _, ret) = self.instance(def, Some(n), None, vec![t], None);
                let arg = self.borrow(x);
                let s = ex(Kind::Call(name, vec![arg]), ret, &span);
                return self.borrow(s);
            }
        }
        self.borrow(x)
    }

    // ------------------------------------------------------------- operators

    fn operate(&mut self, op: BinOp, a: Expr, b: Expr, span: &Span) -> Expr {
        use BinOp::*;
        match op {
            Eq | Ne | Lt | Le | Gt | Ge => {
                let (a, b) = (self.borrow(a), self.borrow(b));
                ex(Kind::Compare(op, bx(a), bx(b)), Ty::Bool, span)
            }
            _ => {
                let t = a.ty.strip().clone();
                let (a, b) = (self.own_as(a, &t), self.own_as(b, &t));
                match op {
                    And if t == Ty::Bool => ex(Kind::And(bx(a), bx(b)), t, span),
                    Or if t == Ty::Bool => ex(Kind::Or(bx(a), bx(b)), t, span),
                    _ => ex(Kind::Arith(op, bx(a), bx(b)), t, span),
                }
            }
        }
    }

    fn binary(&mut self, op: BinOp, a: E<'a>, b: E<'a>, e: E<'a>, want: Option<&Ty>) -> Expr {
        let span = &e.span;
        if op == BinOp::Pipe {
            let (step, label) = match &b.kind {
                ExprKind::Try { expr, label } => (&**expr, Some(label.as_ref())),
                _ => (b, None),
            };
            // `x |> f a` is `f x a` (D149).
            let (f, mut args): (E<'a>, Args<'a>) = match &step.kind {
                ExprKind::Call(f, args) => (f, args.iter().map(|x| (x.label.clone(), Arg::Ast(&x.value))).collect()),
                _ => (step, vec![]),
            };
            args.insert(0, (None, Arg::Ast(a)));
            return match label {
                Some(l) => {
                    let r = self.apply(f, args, None, b, None);
                    self.try_(r, l, span)
                }
                None => self.apply(f, args, None, e, want),
            };
        }
        if matches!(op, BinOp::Shr | BinOp::Compose) && matches!(self.type_of(e), Ty::Fn(..)) {
            // `f >> g` is `fun x -> g (f x)` (D322).
            let Ty::Fn(_, mid) = self.type_of(a) else { return unit(span) };
            return self.closure(e, want, |l, mut ps, ret| {
                let m = l.apply(a, vec![(None, Arg::Core(ps.remove(0)))], Some((*mid).clone()), a, None);
                let r = l.apply(b, vec![(None, Arg::Core(m))], Some(ret.clone()), b, None);
                l.own_as(r, ret)
            });
        }
        let x = self.expr(a, None);
        let y = self.expr(b, None);
        self.operate(op, x, y, span)
    }

    fn try_(&mut self, x: Expr, label: Option<&'a TryLabel>, span: &Span) -> Expr {
        let x = if matches!(x.ty, Ty::Ref(_) | Ty::RefMut(_)) { deref_all(x) } else { x };
        let x = self.take(x);
        let ret = self.cx.ret.last().cloned().unwrap_or(Ty::Unit);
        let (good, bad, ok, failure) = match &x.ty {
            Ty::Option(t) => ("Some", "None", (**t).clone(), None),
            Ty::Result(t, e) => ("Ok", "Err", (**t).clone(), Some((**e).clone())),
            _ => {
                self.unsupported(span, "this `try`");
                return unit(span);
            }
        };
        let vs = self.variants(&x.ty);
        let variant = |n: &str| vs.iter().find(|v| v.name == n).unwrap().clone();
        let value = self.fresh("value");
        let error = self.fresh("error");
        let good_arm = crate::core::Arm {
            pat: Pat::Variant(x.ty.clone(), variant(good), vec![Pat::Bind(value.clone(), ok.clone(), false)]),
            guard: None,
            body: ex(Kind::Move(bx(ex(Kind::Local(value), ok.clone(), span))), ok.clone(), span),
        };
        let err_value = failure
            .as_ref()
            .map(|t| ex(Kind::Move(bx(ex(Kind::Local(error.clone()), t.clone(), span))), t.clone(), span));
        let target = match &ret {
            Ty::Result(_, e) => (**e).clone(),
            _ => Ty::Unit,
        };
        let returned = match (label, err_value) {
            (None, None) => ex(Kind::Variant("None".into(), vec![]), ret.clone(), span),
            (None, Some(e)) => {
                let e = self.convert_error(e, &target, span);
                ex(Kind::Variant("Err".into(), vec![e]), ret.clone(), span)
            }
            (Some(TryLabel::Context(c)), e) => {
                let c = self.expr(c, Some(&Ty::Str));
                let mut parts = vec![Part::Hole(self.displayed(c), None)];
                if let Some(e) = e {
                    parts.push(Part::Text(": ".into()));
                    parts.push(Part::Hole(self.displayed(e), None));
                }
                let m = ex(Kind::Format(parts), Ty::Str, span);
                let e = ex(Kind::Std("error.new", vec![m]), Ty::Error, span);
                ex(Kind::Variant("Err".into(), vec![e]), ret.clone(), span)
            }
            (Some(TryLabel::Variant { name, payload }), e) => {
                let def = self.variants(&target).into_iter().find(|v| v.name == *name);
                let field = def.and_then(|d| d.fields.first().map(|f| f.ty.clone()));
                let payload = match (payload, e, field) {
                    (Some(p), _, Some(t)) => vec![self.tail(p, &t)],
                    (None, Some(e), _) => vec![e],
                    _ => vec![],
                };
                let v = ex(Kind::Variant(name.clone(), payload), target.clone(), span);
                ex(Kind::Variant("Err".into(), vec![v]), ret.clone(), span)
            }
        };
        let subs = failure.map(|t| vec![Pat::Bind(error, t, false)]).unwrap_or_default();
        let bad_arm = crate::core::Arm {
            pat: Pat::Variant(x.ty.clone(), variant(bad), subs),
            guard: None,
            body: ex(Kind::Return(bx(returned)), ok.clone(), span),
        };
        ex(Kind::Match(bx(x), vec![good_arm, bad_arm]), ok, span)
    }

    /// `try` turns an error into the function's error type (D259).
    fn convert_error(&mut self, e: Expr, target: &Ty, span: &Span) -> Expr {
        if &e.ty == target {
            return e;
        }
        if *target == Ty::Error {
            let shown = self.displayed(e);
            let m = ex(Kind::Format(vec![Part::Hole(shown, None)]), Ty::Str, span);
            return ex(Kind::Std("error.new", vec![m]), Ty::Error, span);
        }
        if let Ty::Named(n, _) = target {
            let froms: Vec<String> = self
                .enums
                .get(n)
                .map(|d| d.variants.iter().filter(|v| v.from).map(|v| v.name.clone()).collect())
                .unwrap_or_default();
            let vs = self.variants(target);
            if let Some(v) =
                vs.iter().find(|v| froms.contains(&v.name) && v.fields.first().is_some_and(|f| f.ty == e.ty))
            {
                return ex(Kind::Variant(v.name.clone(), vec![e]), target.clone(), span);
            }
        }
        self.unsupported(span, "this error conversion");
        e
    }

    // ------------------------------------------------------------- closures

    /// A closure of the type wanted, or the type the checker found.
    fn closure(&mut self, e: E<'a>, want: Option<&Ty>, body: impl FnOnce(&mut Self, Vec<Expr>, &Ty) -> Expr) -> Expr {
        let found = self.type_of(e);
        let want = want.map(|t| t.strip().clone()).filter(|t| matches!(t, Ty::Fn(..))).unwrap_or(found);
        let Ty::Fn(ps, ret) = want.clone() else {
            self.unsupported(&e.span, "this function value");
            return unit(&e.span);
        };
        let names: Vec<(String, Ty)> = ps.into_iter().map(|t| (self.fresh("arg"), t)).collect();
        self.cx.ret.push((*ret).clone());
        let b = self.scoped(|l| {
            for (n, t) in &names {
                l.cx.vars.insert(n.clone(), Var { ty: t.clone(), mutable: true, param: None });
            }
            let args = names.iter().map(|(n, _)| l.local(n, &e.span)).collect();
            let b = body(l, args, &ret);
            l.own_as(b, &ret)
        });
        self.cx.ret.pop();
        ex(Kind::Closure(names, bx(b)), want, &e.span)
    }

    /// A named function used as a value.
    fn function_value(&mut self, f: E<'a>, want: Option<&Ty>) -> Expr {
        self.closure(f, want, |l, ps, ret| {
            let args = ps.into_iter().map(|p| (None, Arg::Core(p))).collect();
            l.apply(f, args, Some(ret.clone()), f, None)
        })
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
