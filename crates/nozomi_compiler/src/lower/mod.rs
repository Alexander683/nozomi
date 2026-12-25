//! AST and checker types to the typed core (`core.rs`).
//!
//! - **Generics:** each function is copied once per set of argument types.
//!   Only the functions of `std/core/vector.nz` stay generic.
//! - **Borrow modes (D196):** a parameter without an annotation starts as a
//!   read-only borrow. When its body changes it, it becomes `&mut`; when its
//!   body moves it, it is taken by value. The whole program is lowered again
//!   until no mode changes.
//! - **Local functions** become top-level functions; what they capture is
//!   passed along as extra parameters, whose modes are inferred the same way.
//!
//! What this can't compile yet is an `unsupported` error, never wrong code.

mod calls;
mod dyn_values;
mod expressions;
mod functions;
mod library;
mod lints;
mod ownership;
mod patterns;
mod rust_calls;
mod statements;
mod types;

use crate::ast::{
    self, Arm, BinOp, EnumDef, ExprKind, FnDef, Pat as APat, PatKind, Receiver, Span, StrPart, StructDef, TryLabel,
    Type, UnOp, VariantPayload,
};
use crate::check::{self, CheckError, Typed};
use crate::core::*;
use crate::dyn_traits::{dyn_type, is_dyn};
use crate::fix::{Applies, Fix};
use crate::lanes::lanes;
use crate::rust_crates::{Crates, RustTy, NEG, NOT};
use patterns::alternatives;
use rust_calls::{is_rust, lent_items, starts_in_rust};
use std::collections::{HashMap, HashSet};

type E<'a> = &'a ast::Expr;

pub(crate) use check::INTS;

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
    /// The variables a `move fun` around this has a copy of.
    copied: HashSet<String>,
    /// The words of a loop, which are a part of the text it goes through. One is
    /// copied where the program keeps it.
    parts: HashSet<String>,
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
    generics: Vec<(String, Vec<String>)>,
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
    /// Does `main` need the function being lowered?
    is_used: bool,
    errors: Vec<CheckError>,
    names: HashMap<Key, String>,
    jobs: Vec<Job<'a>>,
    types: Vec<Ty>,
    /// The types that become a `dyn`, and which.
    dyns: Vec<(Ty, Ty)>,
    counter: usize,
    /// The expression whose type was asked for last.
    at: Span,
    /// Where each variable gets its name.
    bound: HashMap<String, usize>,
    /// See `Program::borrows`.
    borrows: HashMap<usize, bool>,
    /// Where each `mut` is, with its pattern and name, and which of those
    /// something changes.
    mutable: HashMap<usize, (Span, String)>,
    changed_names: HashSet<usize>,
    warnings: Vec<CheckError>,
    /// The function that is being made a value.
    value_of: Option<E<'a>>,
    cx: Ctx<'a>,
    crates: &'a Crates,
    /// The Maps that a `HashMap` turns into, and the `insert` of each.
    filled: HashMap<Ty, String>,
}

/// Lower a checked file. The checker must have found no errors.
pub fn lower<'a>(file: &'a ast::File, typed: Typed<'a>, crates: &'a Crates) -> Result<Program, Vec<CheckError>> {
    lower_from(file, typed, crates, false)
}

/// With every function of the program, also those that `main` doesn't use,
/// except generic ones that nothing calls. It needs no `main`.
pub fn lower_all<'a>(file: &'a ast::File, typed: Typed<'a>, crates: &'a Crates) -> Result<Program, Vec<CheckError>> {
    lower_from(file, typed, crates, true)
}

fn lower_from<'a>(
    file: &'a ast::File,
    typed: Typed<'a>,
    crates: &'a Crates,
    all: bool,
) -> Result<Program, Vec<CheckError>> {
    let mut l = Lowerer {
        t: typed,
        structs: HashMap::new(),
        enums: HashMap::new(),
        consts: HashMap::new(),
        modes: HashMap::new(),
        changed: false,
        is_used: true,
        errors: Vec::new(),
        names: HashMap::new(),
        jobs: Vec::new(),
        types: Vec::new(),
        dyns: Vec::new(),
        counter: 0,
        at: 0..0,
        bound: HashMap::new(),
        borrows: HashMap::new(),
        warnings: Vec::new(),
        mutable: HashMap::new(),
        changed_names: HashSet::new(),
        value_of: None,
        cx: Ctx::default(),
        crates,
        filled: HashMap::new(),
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
            | ast::Stmt::Type(_)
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
    if main.is_none() && !all {
        l.error("no-main", &(0..0), "there is no `main` to build");
        return Err(l.errors);
    }
    let roots = if all { l.roots(file) } else { Vec::new() };
    loop {
        l.changed = false;
        l.is_used = true;
        l.errors.clear();
        l.names.clear();
        l.borrows.clear();
        l.warnings.clear();
        l.mutable.clear();
        l.changed_names.clear();
        l.types.clear();
        l.counter = 0;
        let program = l.program(main, &roots);
        if !l.changed {
            l.errors.sort_by_key(|e| e.span.start);
            l.errors.dedup_by(|a, b| a.span == b.span && a.message == b.message);
            if !l.errors.is_empty() {
                return Err(l.errors);
            }
            return Ok(Program { warnings: l.warnings(), ..program });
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
        Kind::Field(b, ..) | Kind::Index(b, _) | Kind::Deref(b) | Kind::Ref(b) | Kind::RefMut(b) => root(b),
        _ => None,
    }
}
/// `count_12` was `count` in the source.
pub fn source_name(core: &str) -> &str {
    core.rsplit_once('_').map(|p| p.0).unwrap_or(core)
}

impl<'a> Lowerer<'a> {
    fn error(&mut self, code: &'static str, span: &Span, message: impl Into<String>) -> &mut CheckError {
        self.errors.push(CheckError::new(code, span, message));
        self.errors.last_mut().unwrap()
    }
    /// Something the program can have as long as `main` doesn't need it.
    fn unsupported(&mut self, span: &Span, what: &str) {
        if !self.is_used {
            return;
        }
        let span = if span.is_empty() { &self.at.clone() } else { span };
        let message = format!("`nozomi build` can't compile {what} yet");
        if self.errors.iter().any(|e| e.message == message) {
            return;
        }
        let runs = !self.crates.is_used();
        let e = self.error("unsupported", span, message);
        e.help = runs.then(|| "`nozomi run` can still run this program".into());
    }
    fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("{}_{}", base.replace('.', "_"), self.counter)
    }
}

fn diverges(e: &Expr) -> bool {
    matches!(e.kind, Kind::Return(_) | Kind::Break | Kind::Next | Kind::Todo)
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
