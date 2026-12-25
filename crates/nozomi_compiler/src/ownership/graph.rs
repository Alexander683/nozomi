//! A function of the core as a graph of steps.

use super::CheckError;
use crate::ast::Span;
use crate::core::*;
use std::collections::{HashMap, HashSet};

/// A variable, or a value that has no name.
pub struct Local {
    /// Its name in the source, unless it has none.
    pub name: Option<String>,
    pub ty: Ty,
    /// Can it hold a borrow?
    pub holds: bool,
    /// Is it moved, and not copied?
    pub moves: bool,
    /// The header of a part of a Vector.
    pub is_part: bool,
    /// The parts of it with a `drop` that can still use what they hold.
    pub drops: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Field(String),
    /// An element. Which one isn't known.
    Item,
    /// Through a reference; `true` if it is a `&mut`.
    Deref(bool),
}

/// A variable, and the way from it: `order.items[_].price`.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub local: usize,
    pub path: Vec<Step>,
}

impl Place {
    fn of(local: usize) -> Place {
        Place { local, path: Vec::new() }
    }
    fn then(mut self, step: Step) -> Place {
        self.path.push(step);
        self
    }
    pub fn is_behind_reference(&self) -> bool {
        self.path.iter().any(|s| matches!(s, Step::Deref(_)))
    }
}

/// What a value holds that comes from another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    /// The same borrows: a copy, or a part of it.
    Same(usize),
    /// The borrows inside what it points to: `pop` of a `&mut Vector<&T>`.
    Inside(usize),
}

#[derive(Clone, Debug)]
pub enum Act {
    Read(Place),
    Move(Place),
    /// The whole place gets a new value.
    Write(Place),
    /// `place += …`
    Change(Place),
    Borrow {
        to: usize,
        place: Place,
        mutable: bool,
        carries: bool,
    },
    /// `to` holds the borrows that the value in `place` holds.
    Load {
        to: usize,
        place: Place,
    },
    Hold {
        to: usize,
        from: Vec<From>,
    },
    /// What `into` points to can now also hold these: `names.push name`.
    Store {
        into: usize,
        from: Vec<From>,
    },
    /// The same for a place.
    StoreAt {
        into: Place,
        from: usize,
    },
    Use(usize),
    /// Other tasks run here, while these may have a lock.
    Wait(Vec<usize>),
    Start(usize),
    End(usize),
    Return(usize),
    Nothing,
}

pub struct Node {
    /// A borrow that `x.clone` makes, and where that expression ends.
    pub clone_until: Option<usize>,
    pub act: Act,
    pub span: Span,
    pub next: Vec<usize>,
}

/// The steps of a function, and of each closure in it.
pub struct Graph {
    pub locals: Vec<Local>,
    /// Is there a `let count = &mut …`?
    pub keeps_mut_borrow: bool,
    pub bodies: Vec<Vec<Node>>,
    /// Stand-ins for what the parameters borrow, with the parameter's number
    /// and whether it is about the borrows inside its value.
    pub origins: Vec<(usize, usize, bool)>,
    /// Errors that need no more than one step to see.
    pub errors: Vec<CheckError>,
}

struct Scope {
    locals: Vec<usize>,
    /// Values without a name live until the end of the statement.
    is_statement: bool,
}

struct Loop {
    head: usize,
    exit: usize,
    scopes: usize,
}

struct Builder<'a> {
    fns: HashMap<&'a str, &'a Function>,
    types: HashMap<&'a Ty, &'a TypeDef>,
    lent_types: &'a HashSet<String>,
    locals: Vec<Local>,
    keeps_mut_borrow: bool,
    names: HashMap<String, usize>,
    bodies: Vec<Vec<Node>>,
    nodes: Vec<Node>,
    /// The step before the next one.
    at: usize,
    scopes: Vec<Scope>,
    loops: Vec<Loop>,
    /// The parameters that still have what they hold when the function returns, such
    /// as a `&mut Vector<&String>`. The body of a `Task.scope` has its tasks as a
    /// parameter, and waits for them.
    lasting: Vec<usize>,
    /// Does a value without a name, made here, live as long as the variable
    /// it is for? As in `let r = &make x`.
    lasts: bool,
    /// Does it matter where borrows come from that the caller has?
    is_open: bool,
    origins: Vec<(usize, usize, bool)>,
    errors: Vec<CheckError>,
}

pub fn build(p: &Program, f: &Function) -> Graph {
    build_as(p, f, false)
}
/// With a stand-in for everything that the parameters borrow.
pub fn build_open(p: &Program, f: &Function) -> Graph {
    build_as(p, f, true)
}
fn build_as<'a>(p: &'a Program, f: &'a Function, is_open: bool) -> Graph {
    let mut b = Builder {
        fns: p.fns.iter().map(|f| (f.name.as_str(), f)).collect(),
        types: p.types.iter().map(|t| (&t.ty, t)).collect(),
        lent_types: &p.lent_types,
        locals: Vec::new(),
        keeps_mut_borrow: false,
        names: HashMap::new(),
        bodies: Vec::new(),
        nodes: Vec::new(),
        at: 0,
        scopes: Vec::new(),
        loops: Vec::new(),
        lasting: Vec::new(),
        lasts: false,
        is_open,
        origins: Vec::new(),
        errors: Vec::new(),
    };
    b.body(&f.params, &f.body);
    let nodes = std::mem::take(&mut b.nodes);
    b.bodies.push(nodes);
    Graph {
        locals: b.locals,
        keeps_mut_borrow: b.keeps_mut_borrow,
        bodies: b.bodies,
        origins: b.origins,
        errors: b.errors,
    }
}

/// Everything else in a call can be worked out after `&mut xs`.
fn is_simple(x: &Expr) -> bool {
    match &x.kind {
        Kind::Int(_) | Kind::Bool(_) | Kind::Char(_) | Kind::Float(_) | Kind::Closure { .. } => true,
        Kind::Copy(p) | Kind::Move(p) => matches!(p.kind, Kind::Local(_)),
        _ => false,
    }
}

impl Builder<'_> {
    // ------------------------------------------------------------- steps

    fn add(&mut self, act: Act, span: &Span) -> usize {
        self.nodes.push(Node { clone_until: None, act, span: span.clone(), next: Vec::new() });
        self.nodes.len() - 1
    }
    fn then(&mut self, act: Act, span: &Span) {
        let node = self.add(act, span);
        self.go_to(node);
        self.at = node;
    }
    fn go_to(&mut self, node: usize) {
        self.nodes[self.at].next.push(node);
    }
    /// What follows is never reached.
    fn stop(&mut self) {
        self.at = self.add(Act::Nothing, &(0..0));
    }

    fn holds(&self, ty: &Ty) -> bool {
        self.holds_in(ty, &mut Vec::new())
    }
    fn holds_in(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        match ty {
            Ty::Ref(_) | Ty::RefMut(_) | Ty::Fn(..) | Ty::Future(_) | Ty::Tasks(_) => true,
            Ty::Vector(t) | Ty::Option(t) | Ty::Ptr(t, _) => self.holds_in(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.holds_in(a, seen) || self.holds_in(b, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.holds_in(t, seen)),
            Ty::Named(n, args) if n.starts_with("Rust.") => {
                self.lent_types.contains(n) || args.iter().any(|t| self.holds_in(t, seen))
            }
            Ty::Named(..) if !seen.contains(ty) => {
                seen.push(ty.clone());
                self.fields(ty).iter().any(|f| self.holds_in(&f.ty, seen))
            }
            _ => false,
        }
    }

    /// Is there a guard of a `Mutex` in this type?
    fn has_lock(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        match ty {
            Ty::Vector(t) | Ty::Option(t) => self.has_lock(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.has_lock(a, seen) || self.has_lock(b, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.has_lock(t, seen)),
            Ty::Named(n, _) if n == "Mutex.Guard" => true,
            Ty::Named(..) if !seen.contains(ty) => {
                seen.push(ty.clone());
                self.fields(ty).iter().any(|f| self.has_lock(&f.ty, seen))
            }
            _ => false,
        }
    }

    /// Can something of this type spawn tasks?
    fn spawns(&self, ty: &Ty) -> bool {
        self.spawns_in(ty, &mut Vec::new())
    }
    fn spawns_in(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        match ty.strip() {
            Ty::Tasks(_) => true,
            Ty::Vector(t) | Ty::Option(t) => self.spawns_in(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.spawns_in(a, seen) || self.spawns_in(b, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.spawns_in(t, seen)),
            ty @ Ty::Named(..) if !seen.contains(ty) => {
                seen.push(ty.clone());
                self.fields(ty).iter().any(|f| self.spawns_in(&f.ty, seen))
            }
            _ => false,
        }
    }

    /// Does using a value of this type as a whole move it?
    fn is_moved(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Str | Ty::Vector(_) | Ty::Map(..) | Ty::RefMut(_) | Ty::Error | Ty::Atomic(_) => true,
            Ty::Future(_) | Ty::Tasks(_) => true,
            Ty::Option(t) => self.is_moved(t),
            Ty::Result(a, b) => self.is_moved(a) || self.is_moved(b),
            Ty::Tuple(ts) => ts.iter().any(|t| self.is_moved(t)),
            Ty::Named(..) => self.types.get(ty).is_some_and(|t| !t.copy),
            _ => false,
        }
    }
    fn fields(&self, ty: &Ty) -> Vec<&Field> {
        match self.types.get(ty).map(|t| &t.kind) {
            Some(TypeKind::Struct(fields)) => fields.iter().collect(),
            Some(TypeKind::Enum(variants)) => variants.iter().flat_map(|v| &v.fields).collect(),
            None => vec![],
        }
    }
    fn find_drops(&self, ty: &Ty, place: Place, drops: &mut Vec<Place>) {
        let def = self.types.get(ty);
        match (ty, def.map(|t| &t.kind)) {
            (Ty::Tuple(ts), _) => {
                for (i, t) in ts.iter().enumerate() {
                    self.find_drops(t, place.clone().then(Step::Field(i.to_string())), drops);
                }
            }
            (_, Some(TypeKind::Struct(fields))) if def.is_some_and(|t| t.drop.is_none()) => {
                for f in fields {
                    self.find_drops(&f.ty, place.clone().then(Step::Field(f.name.clone())), drops);
                }
            }
            _ if self.drop_uses(ty, &mut Vec::new()) => drops.push(place),
            _ => {}
        }
    }
    /// Can the end of such a value use what it holds? The end of a Vector of
    /// borrows doesn't.
    fn drop_uses(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        match ty {
            Ty::Vector(t) | Ty::Option(t) => self.drop_uses(t, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self.drop_uses(a, seen) || self.drop_uses(b, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.drop_uses(t, seen)),
            Ty::Named(..) if !seen.contains(ty) => {
                seen.push(ty.clone());
                let has_own = self.types.get(ty).is_some_and(|t| t.drop.is_some());
                has_own && self.holds(ty) || self.fields(ty).iter().any(|f| self.drop_uses(&f.ty, seen))
            }
            _ => false,
        }
    }
    /// The type of what is in a place, if it's a variable or a field.
    fn type_of(&self, place: &Place) -> Option<Ty> {
        let mut ty = self.locals[place.local].ty.clone();
        for step in &place.path {
            let Step::Field(name) = step else { return None };
            ty = match &ty {
                Ty::Tuple(ts) => ts.get(name.parse::<usize>().ok()?)?.clone(),
                _ => match &self.types.get(&ty)?.kind {
                    TypeKind::Struct(fields) => fields.iter().find(|f| f.name == *name)?.ty.clone(),
                    TypeKind::Enum(_) => return None,
                },
            };
        }
        Some(ty)
    }

    // ------------------------------------------------------------- variables

    fn local(&mut self, name: Option<String>, ty: &Ty) -> usize {
        let holds = self.holds(ty);
        let moves = self.is_moved(ty);
        let mut drops = Vec::new();
        self.find_drops(ty, Place::of(self.locals.len()), &mut drops);
        self.locals.push(Local { name, ty: ty.clone(), holds, moves, is_part: false, drops });
        self.locals.len() - 1
    }
    fn declare(&mut self, name: &str, ty: &Ty, span: &Span) -> usize {
        let source = name.rsplit_once('_').map_or(name, |p| p.0).to_string();
        let local = self.local(Some(source), ty);
        self.names.insert(name.to_string(), local);
        self.scopes.last_mut().unwrap().locals.push(local);
        self.then(Act::Start(local), span);
        local
    }
    fn unnamed(&mut self) -> usize {
        self.locals.push(Local { name: None, ty: Ty::Unit, holds: true, moves: false, is_part: false, drops: vec![] });
        self.locals.len() - 1
    }
    /// A value that holds borrows for a while, and has no place of its own.
    fn held(&mut self, from: Vec<From>, span: &Span) -> usize {
        let to = self.unnamed();
        self.then(Act::Hold { to, from }, span);
        to
    }
    /// A place for a value that has no name.
    fn temporary(&mut self, value: Option<usize>, ty: &Ty, span: &Span, lasts: bool) -> usize {
        let local = self.local(None, ty);
        let scope = self.scopes.iter_mut().rev().find(|s| s.is_statement != lasts);
        scope.expect("a function has a scope").locals.push(local);
        self.then(Act::Start(local), span);
        if let Some(value) = value {
            self.locals[local].holds = true;
            self.then(Act::Hold { to: local, from: vec![From::Same(value)] }, span);
        }
        local
    }

    fn scope<T>(&mut self, is_statement: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(Scope { locals: Vec::new(), is_statement });
        let value = f(self);
        let scope = self.scopes.pop().unwrap();
        self.end(&scope.locals);
        value
    }
    fn end(&mut self, locals: &[usize]) {
        for &local in locals.iter().rev() {
            self.then(Act::End(local), &(0..0));
        }
    }
    /// A jump ends the scopes it leaves.
    fn leave(&mut self, scopes: usize) {
        let left: Vec<usize> = self.scopes[scopes..].iter().flat_map(|s| s.locals.clone()).collect();
        self.end(&left);
    }

    // ------------------------------------------------------------- functions

    fn body(&mut self, params: &[(String, Ty)], body: &Expr) {
        self.at = self.add(Act::Nothing, &body.span);
        self.scopes.push(Scope { locals: Vec::new(), is_statement: false });
        let is_open = std::mem::take(&mut self.is_open);
        for (i, (name, ty)) in params.iter().enumerate() {
            let local = self.declare(name, ty, &body.span);
            let is_kept = matches!(ty, Ty::Ref(of) | Ty::RefMut(of) if self.holds(of));
            if is_kept || self.spawns(ty) {
                self.lasting.push(local);
            }
            // A copy of a shared borrow leads to the same value.
            if is_open && self.holds(ty) || is_kept && matches!(ty, Ty::Ref(_)) {
                self.origin(i, local, ty, &body.span);
            }
        }
        let result = self.tail(body);
        self.use_lasting();
        self.give_back(result, &last(body).span);
        self.then(Act::Nothing, &body.span);
        self.scopes.pop();
    }
    /// Lets a parameter start with a borrow of something outside.
    fn origin(&mut self, i: usize, param: usize, ty: &Ty, span: &Span) {
        let mut outside = |inside| {
            let to = self.unnamed();
            self.origins.push((to, i, inside));
            to
        };
        let (value, inside) = (outside(false), outside(true));
        let mut borrow = |to, of, mutable| {
            self.then(Act::Borrow { to, place: Place::of(of), mutable, carries: true }, span);
        };
        borrow(inside, inside, false);
        match ty {
            Ty::Ref(_) | Ty::RefMut(_) => {
                borrow(value, inside, false);
                borrow(param, value, matches!(ty, Ty::RefMut(_)));
            }
            _ => borrow(param, inside, false),
        }
    }
    fn use_lasting(&mut self) {
        for local in self.lasting.clone() {
            self.then(Act::Use(local), &(0..0));
        }
    }
    fn give_back(&mut self, result: Option<usize>, span: &Span) {
        if let Some(result) = result {
            self.then(Act::Return(result), span);
        }
    }

    /// A value whose temporaries end with it, before the variables around it.
    fn tail(&mut self, e: &Expr) -> Option<usize> {
        if self.lasts {
            return self.value(e);
        }
        self.scope(true, |b| b.value(e))
    }

    /// The step for `e`'s value, and what holds its borrows, if it can have
    /// any.
    fn value(&mut self, e: &Expr) -> Option<usize> {
        let lasts = std::mem::take(&mut self.lasts);
        let span = &e.span;
        match &e.kind {
            Kind::Unit
            | Kind::Bool(_)
            | Kind::Int(_)
            | Kind::Float(_)
            | Kind::Char(_)
            | Kind::Str(_)
            | Kind::Limit(_)
            | Kind::Ordering(_) => None,
            Kind::Local(_) | Kind::Field(..) | Kind::Index(..) | Kind::Deref(_) => {
                let place = self.place(e);
                self.read(place, &e.ty, span)
            }
            // `fun` values that only borrow can be used again after a move.
            Kind::Move(p) if matches!(p.ty, Ty::Fn(..)) => self.value(p),
            Kind::Copy(p) => self.value(p),
            Kind::Move(p) => {
                let place = self.place(p);
                let value = self.holds(&p.ty).then(|| self.load(place.clone(), span));
                self.then(Act::Move(place), span);
                value
            }
            Kind::Ref(p) if matches!(p.kind, Kind::Str(_)) => Some(self.held(vec![], span)),
            Kind::Ref(p) => Some(self.borrow(p, false, lasts, span)),
            Kind::RefMut(p) => Some(self.borrow(p, true, lasts, span)),
            Kind::Arith(_, a, b, _) | Kind::Compare(_, a, b) | Kind::Range(a, b, _) => {
                let values = [self.value(a), self.value(b)];
                self.use_all(&values, span);
                None
            }
            Kind::And(a, b) | Kind::Or(a, b) => {
                self.tail(a);
                let short = self.at;
                self.tail(b);
                self.join(&[short, self.at]);
                None
            }
            Kind::Not(a) | Kind::Neg(a) => self.value(a),
            Kind::Call(name, xs) => self.call(name, xs, e),
            Kind::CallValue(f, xs) => {
                let f = self.value(f);
                let values: Vec<_> = xs.iter().map(|x| self.value(x)).collect();
                self.use_all(&values, span);
                self.use_all(&[f], span);
                let mut same: Vec<_> = self.not_functions(xs, &values).into_iter().map(|v| From::Same(v.1)).collect();
                if matches!(e.ty, Ty::Future(_)) {
                    // It runs later, with what the function has captured.
                    same.extend(values.iter().chain([&f]).flatten().map(|v| From::Same(*v)));
                }
                self.holds(&e.ty).then(|| self.held(same, span))
            }
            Kind::Std(name, xs) => self.std(name, xs, e),
            Kind::Closure { params, body, moves } => Some(self.closure(params, body, *moves, span)),
            Kind::Await(x) => {
                let result = match &x.kind {
                    Kind::Call(name, xs) => self.call(name, xs, e),
                    _ => {
                        let value = self.value(x);
                        self.use_all(&[value], span);
                        let from = value.map(From::Same).into_iter().collect();
                        self.holds(&e.ty).then(|| self.held(from, span))
                    }
                };
                let all = self.scopes.iter().flat_map(|s| &s.locals).copied();
                let locks: Vec<usize> = all.filter(|l| self.has_lock(&self.locals[*l].ty, &mut Vec::new())).collect();
                if !locks.is_empty() {
                    self.then(Act::Wait(locks), span);
                }
                result
            }
            Kind::Scope(name, body) => {
                let Ty::Future(result) = &e.ty else { unreachable!() };
                let error = if let Ty::Result(_, e) = &**result { e.clone() } else { Box::new(Ty::Unit) };
                Some(self.closure(&[(name.clone(), Ty::Tasks(error))], body, false, span))
            }
            Kind::Keeping(values, _) => self.parts(values.iter().map(|v| &v.1), e, false),
            Kind::Tuple(xs) | Kind::Variant(_, xs) => self.parts(xs.iter(), e, lasts),
            Kind::Vector(xs) => self.parts(xs.iter(), e, false),
            Kind::Struct(fields) => self.parts(fields.iter().map(|f| &f.1), e, lasts),
            Kind::Update(base, fields) => {
                self.parts([&**base].into_iter().chain(fields.iter().map(|f| &f.1)), e, false)
            }
            Kind::Format(parts) => {
                self.holes(parts, span);
                None
            }
            Kind::If(c, t, f) => {
                self.tail(c);
                let test = self.at;
                let result = self.result(&e.ty);
                self.lasts = lasts;
                let value = self.tail(t);
                self.hold_result(result, value, span);
                let then = self.at;
                self.at = test;
                if let Some(f) = f {
                    self.lasts = lasts;
                    let value = self.tail(f);
                    self.hold_result(result, value, span);
                }
                self.lasts = false;
                self.join(&[then, self.at]);
                result
            }
            Kind::Match(subject, arms) => self.scope(false, |b| b.arms(subject, arms, e, lasts)),
            Kind::Block(stmts, tail) => self.scope(false, |b| {
                for s in stmts {
                    b.stmt(s);
                }
                b.lasts = lasts;
                let value = tail.as_ref().and_then(|t| b.tail(t));
                b.lasts = false;
                value
            }),
            Kind::Return(x) => {
                let value = self.tail(x);
                if !self.lasting.is_empty() {
                    // What they hold has to be there after this.
                    self.leave(1);
                    self.use_lasting();
                }
                self.give_back(value, &last(x).span);
                self.stop();
                None
            }
            Kind::Break | Kind::Next => {
                let around = self.loops.last().expect("a loop");
                let (scopes, to) =
                    (around.scopes, if matches!(e.kind, Kind::Break) { around.exit } else { around.head });
                self.leave(scopes);
                self.go_to(to);
                self.stop();
                None
            }
            Kind::Dyn(x) => self.value(x),
            Kind::Todo | Kind::Dispatch(..) => {
                self.stop();
                None
            }
            Kind::Rust(f, xs) => {
                let values: Vec<_> = xs.iter().map(|x| self.value(x)).collect();
                self.use_all(&values, span);
                let from = f.lends.iter().filter_map(|(i, inside)| {
                    let v = (*values.get(*i)?)?;
                    Some(if *inside { From::Inside(v) } else { From::Same(v) })
                });
                let from = from.collect();
                self.holds(&e.ty).then(|| self.held(from, span))
            }
            Kind::FromRust(_, x) => {
                let v = self.value(x);
                self.holds(&e.ty).then(|| self.held(v.into_iter().map(From::Same).collect(), span))
            }
            Kind::InRust { name, place, body, .. } => self.scope(false, |b| {
                let there = b.value(place);
                b.declare(name, &Ty::Unit, span);
                let value = b.value(body);
                b.use_all(&[there], span);
                value
            }),
            Kind::Each(_, x) => {
                let v = self.value(x);
                self.holds(&e.ty).then(|| self.held(v.into_iter().map(From::Same).collect(), span))
            }
        }
    }

    /// Read a place that stays as it is.
    fn read(&mut self, place: Place, ty: &Ty, span: &Span) -> Option<usize> {
        self.then(Act::Read(place.clone()), span);
        self.holds(ty).then(|| self.load(place, span))
    }
    fn load(&mut self, place: Place, span: &Span) -> usize {
        let to = self.held(vec![], span);
        self.then(Act::Load { to, place }, span);
        to
    }

    fn place(&mut self, e: &Expr) -> Place {
        match &e.kind {
            Kind::Local(name) => match self.names.get(name) {
                Some(&local) => Place::of(local),
                None => Place::of(self.held(vec![], &e.span)),
            },
            Kind::Field(b, name, _) => self.place(b).then(Step::Field(name.clone())),
            Kind::Index(b, i) => {
                self.lasts = false;
                let place = self.place(b);
                self.value(i);
                place.then(Step::Item)
            }
            Kind::Deref(b) => self.place(b).then(Step::Deref(matches!(b.ty, Ty::RefMut(_)))),
            _ => {
                let lasts = self.lasts;
                let value = self.value(e);
                let local = self.temporary(value, &e.ty, &e.span, lasts);
                self.locals[local].is_part = is_part(e);
                Place::of(local)
            }
        }
    }

    fn borrow(&mut self, p: &Expr, mutable: bool, lasts: bool, span: &Span) -> usize {
        self.lasts = lasts;
        let place = self.place(p);
        self.lasts = false;
        let to = self.held(vec![], span);
        let carries = self.holds(&p.ty) || is_part(p);
        self.then(Act::Borrow { to, place, mutable, carries }, span);
        to
    }

    fn use_all(&mut self, values: &[Option<usize>], span: &Span) {
        for value in values.iter().flatten() {
            self.then(Act::Use(*value), span);
        }
    }

    /// The parts of a new value, which holds what they hold.
    fn parts<'e>(&mut self, xs: impl Iterator<Item = &'e Expr>, e: &Expr, lasts: bool) -> Option<usize> {
        let mut values = Vec::new();
        for x in xs {
            self.keeps_mut_borrow |= matches!(x.ty, Ty::RefMut(_));
            self.lasts = lasts;
            values.push(self.value(x));
        }
        self.lasts = false;
        let from = values.into_iter().flatten().map(From::Same).collect();
        self.holds(&e.ty).then(|| self.held(from, &e.span))
    }

    fn holes(&mut self, parts: &[Part], span: &Span) {
        for part in parts {
            if let Part::Hole(x, _) = part {
                self.scope(true, |b| {
                    let value = b.value(x);
                    b.use_all(&[value], span);
                });
            }
        }
    }

    // ------------------------------------------------------------- calls

    /// Arguments, in the order that `rust.rs` works them out.
    fn arguments(&mut self, xs: &[Expr]) -> Vec<Option<usize>> {
        let is_early = xs.first().is_some_and(|x| matches!(x.kind, Kind::RefMut(_))) && !xs[1..].iter().all(is_simple);
        if !is_early {
            return xs.iter().map(|x| self.value(x)).collect();
        }
        let mut values = vec![None];
        for x in &xs[1..] {
            self.lasts = true;
            let value = self.scope(true, |b| b.value(x));
            self.lasts = false;
            values.push(value);
        }
        values[0] = self.value(&xs[0]);
        values
    }

    /// The arguments that a result can hold borrows of.
    fn not_functions<'e>(&self, xs: &'e [Expr], values: &[Option<usize>]) -> Vec<(&'e Expr, usize)> {
        let all = xs.iter().zip(values).filter(|(x, _)| !matches!(x.ty.strip(), Ty::Fn(..)));
        all.filter_map(|(x, v)| Some((x, (*v)?))).collect()
    }

    fn call(&mut self, name: &str, xs: &[Expr], e: &Expr) -> Option<usize> {
        // The borrows in a guard would have to last exactly as long as these.
        if matches!(&e.ty, Ty::Named(n, of) if n == "Mutex" && self.holds(&of[0])) {
            self.errors.push(CheckError {
                help: Some("give it a value of its own, such as a copy made with `.clone`".into()),
                ..CheckError::new("move-out-of-borrow", &e.span, "a `Mutex` can't hold borrowed values")
            });
        }
        let f = self.fns.get(name).copied();
        self.scope(false, |b| {
            let values = b.arguments(xs);
            b.use_all(&values, &e.span);
            let given = b.not_functions(xs, &values);
            let is_generic = f.is_some_and(|f| !f.generics.is_empty());
            let lent = |&(i, inside): &(usize, bool)| {
                let is_borrow = matches!(f?.params[i].1, Ty::Ref(_) | Ty::RefMut(_));
                Some(if inside && is_borrow { From::Inside(values[i]?) } else { From::Same(values[i]?) })
            };
            if let Some(f) = f.filter(|_| is_generic) {
                // `extend &mut more` keeps what is inside.
                let is_lent = |i: usize| matches!(f.params[i].1, Ty::RefMut(_) | Ty::Ref(_));
                b.store(xs, &values, is_lent, &e.span);
            }
            for &(into, from, inside) in f.iter().flat_map(|f| &f.lending.kept) {
                if let (Some(into), Some(from)) = (values[into], lent(&(from, inside))) {
                    b.then(Act::Store { into, from: vec![from] }, &e.span);
                }
            }
            if !b.holds(&e.ty) {
                return None;
            }
            let from = match f.map(|f| &f.lending.returned) {
                _ if matches!(e.ty, Ty::Future(_)) && f.is_some_and(|f| f.is_async) => {
                    values.iter().flatten().map(|v| From::Same(*v)).collect()
                }
                Some(returned) if !returned.is_empty() => returned.iter().filter_map(lent).collect(),
                _ if is_generic => given.iter().map(|(x, v)| inside(x, *v)).collect(),
                _ => given.iter().map(|(_, v)| From::Same(*v)).collect(),
            };
            Some(b.held(from, &e.span))
        })
    }

    fn std(&mut self, name: &str, xs: &[Expr], e: &Expr) -> Option<usize> {
        if let ("print" | "eprint" | "log", Kind::Ref(x)) = (name, &xs.first().map_or(&Kind::Unit, |x| &x.kind)) {
            if let Kind::Format(parts) = &x.kind {
                self.holes(parts, &e.span);
                return None;
            }
        }
        let is_statement = matches!(name, "print" | "eprint" | "log" | "assert");
        self.scope(is_statement, |b| {
            let first = b.nodes.len();
            let values = b.arguments(xs);
            let is_of_part = |x: &Expr| is_lent_part(x) || matches!(&x.kind, Kind::Ref(p) if is_part(p));
            if name == "clone" && !is_of_part(&xs[0]) {
                let borrow = b.nodes[first..].iter_mut().rfind(|n| matches!(n.act, Act::Borrow { .. }));
                borrow.into_iter().for_each(|n| n.clone_until = Some(e.span.end));
            }
            b.use_all(&values, &e.span);
            let given = b.not_functions(xs, &values);
            if matches!(name, "vector.insert" | "vector.append" | "replace") {
                b.store(xs, &values, |_| name == "vector.append", &e.span);
            }
            if name.starts_with("tasks.") {
                b.store(xs, &values, |_| false, &e.span);
            }
            if let ("steps.next", [walk, Expr { kind: Kind::Closure { body, .. }, .. }]) = (name, xs) {
                b.check_items(&walk.ty, body, &e.span);
            }
            // The steps of a chain keep all they use until the last one.
            if name.starts_with("steps.") || matches!(name, "items.copied" | "items.borrowed" | "items.owned") {
                let from = values.iter().flatten().map(|v| From::Same(*v)).collect();
                return Some(b.held(from, &e.span));
            }
            // The words of a text are copied if a borrow of them is in the way.
            if !b.holds(&e.ty) && !is_part(e) || name.starts_with("string.each_") {
                return None;
            }
            let lends = is_part(e) || is_lent_part(e) || matches!(name, "map.keys" | "map.values" | "option.lent");
            let from = given.iter().map(|(x, v)| if lends { From::Same(*v) } else { inside(x, *v) }).collect();
            Some(b.held(from, &e.span))
        })
    }

    /// A step can keep an item while it asks for the next one.
    fn check_items(&mut self, of: &Ty, next: &Expr, span: &Span) {
        let Kind::Call(next, _) = &next.kind else { return };
        if self.fns.get(next.as_str()).is_some_and(|f| f.lending.returned.contains(&(0, false))) {
            let message = format!("the items of a `{of}` are borrowed from it only until the next one");
            self.errors.push(CheckError {
                help: Some("use a loop, which is done with an item before it asks for the next".into()),
                ..CheckError::new("borrow-outlives-value", span, message)
            });
        }
    }

    /// The first argument can keep the others: `names.push name`.
    fn store(&mut self, xs: &[Expr], values: &[Option<usize>], is_lent: impl Fn(usize) -> bool, span: &Span) {
        let (Some(Expr { ty: Ty::RefMut(t), .. }), Some(Some(into))) = (xs.first(), values.first()) else { return };
        if !self.holds(t) {
            return;
        }
        let kept =
            |(i, v): (usize, &Option<usize>)| v.map(|v| if is_lent(i) { From::Inside(v) } else { From::Same(v) });
        let from: Vec<From> = values.iter().enumerate().skip(1).filter_map(kept).collect();
        if !from.is_empty() {
            self.then(Act::Store { into: *into, from }, span);
        }
    }

    // ------------------------------------------------------------- closures

    /// A closure borrows, or takes, what its body uses from outside.
    fn closure(&mut self, params: &[(String, Ty)], body: &Expr, moves: bool, span: &Span) -> usize {
        let first = self.locals.len();
        let at = self.at;
        let nodes = std::mem::take(&mut self.nodes);
        let scopes = std::mem::take(&mut self.scopes);
        let loops = std::mem::take(&mut self.loops);
        let lasting = std::mem::take(&mut self.lasting);
        self.body(params, body);
        let inner = std::mem::replace(&mut self.nodes, nodes);
        self.scopes = scopes;
        self.loops = loops;
        self.lasting = lasting;
        self.at = at;

        let to = self.held(vec![], span);
        for (how, place, span) in captures(&inner, first, moves) {
            if self.spawns(&self.locals[place.local].ty) {
                // What it spawns could borrow from the function itself.
                let message = "a `fun` or an inner scope can't use the tasks of the scope around it";
                self.errors.push(CheckError {
                    help: Some("spawn them in a loop, or in the scope itself".into()),
                    ..CheckError::new("unsupported", &span, message)
                });
            }
            let holds = self.locals[place.local].holds;
            let is_taken = how == How::Take || moves && self.type_of(&place).is_some_and(|t| self.is_moved(&t));
            if holds && (is_taken || moves) {
                self.then(Act::Load { to, place: place.clone() }, &span);
            }
            self.then(
                match how {
                    _ if is_taken => Act::Move(place),
                    _ if moves => Act::Read(place),
                    _ => Act::Borrow { to, place, mutable: how == How::Change, carries: holds },
                },
                &span,
            );
        }
        self.bodies.push(inner);
        to
    }

    // ------------------------------------------------------------- branches

    /// What holds the result of a branch, whichever is taken.
    fn result(&mut self, ty: &Ty) -> Option<usize> {
        self.holds(ty).then(|| self.unnamed())
    }
    fn hold_result(&mut self, result: Option<usize>, value: Option<usize>, span: &Span) {
        if let (Some(to), Some(value)) = (result, value) {
            self.then(Act::Hold { to, from: vec![From::Same(value)] }, span);
        }
    }
    fn join(&mut self, ends: &[usize]) {
        let node = self.add(Act::Nothing, &(0..0));
        for &end in ends {
            self.nodes[end].next.push(node);
        }
        self.at = node;
    }

    /// The value of a `match` or a `let` with a pattern, in a place of its own.
    fn subject(&mut self, e: &Expr) -> Place {
        self.lasts = true;
        let value = self.scope(true, |b| b.value(e));
        self.lasts = false;
        Place::of(self.temporary(value, &e.ty, &e.span, true))
    }

    fn arms(&mut self, subject: &Expr, arms: &[Arm], e: &Expr, lasts: bool) -> Option<usize> {
        let on = self.subject(subject);
        let result = self.result(&e.ty);
        let mut ends = Vec::new();
        for arm in arms {
            self.then(Act::Use(on.local), &subject.span);
            let test = self.at;
            let mut otherwise = vec![test];
            self.scope(false, |b| {
                if let Some((pat, guard)) = &arm.guard {
                    b.scope(false, |b| {
                        b.bind_borrowed(pat, on.clone(), &subject.ty, &guard.span);
                        b.tail(guard);
                    });
                    otherwise.push(b.at);
                }
                b.bind(&arm.pat, on.clone(), &subject.ty, &arm.body.span);
                b.lasts = lasts;
                let value = b.tail(&arm.body);
                b.lasts = false;
                b.hold_result(result, value, &arm.body.span);
            });
            ends.push(self.at);
            self.join(&otherwise);
        }
        self.join(&ends);
        result
    }

    // ------------------------------------------------------------- patterns

    fn bind(&mut self, pat: &Pat, value: Place, ty: &Ty, span: &Span) {
        if matches!(pat, Pat::Bind(_, _, false)) {
            return self.bind_part(pat, value, None, span);
        }
        let (value, seen) = through(value, ty, None);
        self.bind_part(pat, value, seen, span);
    }
    fn bind_borrowed(&mut self, pat: &Pat, value: Place, ty: &Ty, span: &Span) {
        let (value, seen) = through(value, ty, Some(false));
        self.bind_part(pat, value, seen.map(|_| false), span);
    }

    /// `seen` says if the part is behind a reference, and if that is a `&mut`.
    fn bind_part(&mut self, pat: &Pat, place: Place, seen: Option<bool>, span: &Span) {
        match pat {
            Pat::Wild | Pat::Bool(_) | Pat::Int(_) | Pat::Char(_) | Pat::Str(_) => {}
            Pat::Rust(_, p) => {
                let part = self.held(vec![], span);
                self.bind_part(p, Place::of(part), None, span);
            }
            Pat::Bind(name, ty, copy) => {
                let held = match seen {
                    Some(mutable) if !copy => {
                        let to = self.held(vec![], span);
                        let carries = matches!(ty, Ty::Ref(t) | Ty::RefMut(t) if self.holds(t));
                        self.then(Act::Borrow { to, place, mutable, carries }, span);
                        Some(to)
                    }
                    _ => self.holds(ty).then(|| self.load(place, span)),
                };
                let local = self.declare(name, ty, span);
                self.hold_result(Some(local), held, span);
            }
            Pat::Deref(mutable, p) => self.bind_part(p, place.then(Step::Deref(*mutable)), Some(*mutable), span),
            Pat::As(p, b) => {
                self.bind_part(p, place.clone(), seen, span);
                self.bind_part(b, place, seen, span);
            }
            Pat::Tuple(ps) => {
                for (i, p) in ps.iter().enumerate() {
                    self.bind_part(p, place.clone().then(Step::Field(i.to_string())), seen, span);
                }
            }
            Pat::Struct(_, fields) => {
                for (field, p) in fields {
                    self.bind_part(p, place.clone().then(Step::Field(field.name.clone())), seen, span);
                }
            }
            Pat::Variant(_, variant, ps) => {
                for (i, p) in ps.iter().enumerate() {
                    let step = Step::Field(format!("{}.{i}", variant.name));
                    self.bind_part(p, place.clone().then(step), seen, span);
                }
            }
            Pat::Slice { before, rest, after, .. } => {
                for p in before.iter().chain(rest.as_deref()).chain(after) {
                    self.bind_part(p, place.clone().then(Step::Item), seen, span);
                }
            }
        }
    }

    // ------------------------------------------------------------- statements

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let { pat, value, else_ } => {
                self.keeps_mut_borrow |= matches!(value.ty, Ty::RefMut(_));
                let on = self.subject(value);
                if let Some(e) = else_ {
                    self.then(Act::Use(on.local), &value.span);
                    let test = self.at;
                    self.tail(e);
                    self.stop();
                    self.at = test;
                }
                self.bind(pat, on.clone(), &value.ty, &value.span);
                if self.locals[on.local].name.is_none() && self.has_lock(&value.ty, &mut Vec::new()) {
                    // The names of the pattern have it now.
                    self.then(Act::Move(on), &value.span);
                }
            }
            Stmt::Assign(place, value) => {
                self.lasts = true;
                let new = self.scope(true, |b| b.value(value));
                self.lasts = false;
                self.scope(true, |b| {
                    let into = b.place(place);
                    b.then(Act::Write(into.clone()), &place.span);
                    if let Some(from) = new {
                        b.then(Act::StoreAt { into, from }, &place.span);
                    }
                });
            }
            Stmt::Update(place, _, value, ..) => {
                self.scope(true, |b| b.value(value));
                self.scope(true, |b| {
                    let into = b.place(place);
                    b.then(Act::Change(into), &place.span);
                });
            }
            Stmt::For { pat, iter, body, .. } => self.scope(true, |b| b.for_loop(pat, iter, body)),
            Stmt::While(test, body) => {
                self.then(Act::Nothing, &test.span);
                let head = self.at;
                self.tail(test);
                self.repeat(head, !matches!(test.kind, Kind::Bool(true)), |b| {
                    b.tail(body);
                });
            }
            Stmt::Expr(e) => {
                self.scope(true, |b| b.value(e));
            }
        }
    }

    /// Go round from `head`, or on after the loop if it `ends` without a
    /// `break`.
    fn repeat(&mut self, head: usize, ends: bool, body: impl FnOnce(&mut Self)) {
        let exit = self.add(Act::Nothing, &(0..0));
        if ends {
            self.go_to(exit);
        }
        self.loops.push(Loop { head, exit, scopes: self.scopes.len() });
        self.scope(false, |b| {
            // Tasks go on while the loop runs, even if it never ends.
            let all = b.scopes.iter().flat_map(|s| &s.locals).copied();
            let tasks: Vec<usize> = all.filter(|l| b.spawns(&b.locals[*l].ty)).collect();
            tasks.into_iter().for_each(|l| b.then(Act::Use(l), &(0..0)));
            body(b)
        });
        self.go_to(head);
        self.loops.pop();
        self.at = exit;
    }

    fn for_loop(&mut self, pat: &Pat, iter: &Iter, body: &Expr) {
        let (items, item) = match iter {
            Iter::Range(a, b, _) => {
                self.value(a);
                self.value(b);
                (None, a.ty.clone())
            }
            Iter::Items(x) => {
                let wrap = |t: &Ty| match &x.ty {
                    Ty::Ref(_) => t.clone().by_ref(),
                    Ty::RefMut(_) => Ty::RefMut(Box::new(t.clone())),
                    _ => t.clone(),
                };
                let item = match x.ty.strip() {
                    Ty::Vector(t) => wrap(t),
                    Ty::Map(k, v) => {
                        let key = if matches!(x.ty, Ty::Map(..)) { (**k).clone() } else { (**k).clone().by_ref() };
                        Ty::Tuple(vec![key, wrap(v)])
                    }
                    Ty::Range(t) => (**t).clone(),
                    _ => Ty::Unit,
                };
                (self.value(x), item)
            }
            Iter::User(x, next) => {
                let value = self.value(x);
                let item = match self.fns.get(next.as_str()).map(|f| &f.ret) {
                    Some(Ty::Option(item)) => (**item).clone(),
                    _ => Ty::Unit,
                };
                (value, item)
            }
            Iter::Rust(x, _) | Iter::Parts(x) => {
                self.value(x);
                (None, Ty::Unit)
            }
        };
        let span = &body.span;
        self.then(Act::Nothing, span);
        let head = self.at;
        self.use_all(&[items], span);
        self.repeat(head, true, |b| {
            let from = items.map(From::Same).into_iter().collect();
            let value = b.held(from, span);
            b.bind(pat, Place::of(value), &item, span);
            b.scope(true, |b| b.value(body));
        });
    }
}

fn inside(x: &Expr, value: usize) -> From {
    if matches!(x.ty, Ty::Ref(_) | Ty::RefMut(_)) {
        From::Inside(value)
    } else {
        From::Same(value)
    }
}
/// The value a reference leads to.
fn through(mut place: Place, ty: &Ty, seen: Option<bool>) -> (Place, Option<bool>) {
    match ty {
        Ty::Ref(_) | Ty::RefMut(_) => {
            let mutable = matches!(ty, Ty::RefMut(_));
            place = place.then(Step::Deref(mutable));
            (place, Some(mutable))
        }
        _ => (place, seen),
    }
}

/// The expression that a block's value comes from.
fn last(e: &Expr) -> &Expr {
    match &e.kind {
        Kind::Block(_, Some(tail)) => last(tail),
        _ => e,
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum How {
    Look,
    Change,
    Take,
}

/// What a closure's body uses of the variables before `first`.
fn captures(body: &[Node], first: usize, moves: bool) -> Vec<(How, Place, Span)> {
    let mut all: Vec<(How, Place, Span)> = Vec::new();
    for node in body {
        let (how, place) = match &node.act {
            Act::Read(p) | Act::Load { place: p, .. } | Act::Borrow { place: p, mutable: false, .. } => (How::Look, p),
            Act::Borrow { place: p, .. } | Act::Write(p) | Act::Change(p) => (How::Change, p),
            Act::Move(p) => (How::Take, p),
            _ => continue,
        };
        if place.local >= first {
            continue;
        }
        let mut place = place.clone();
        let is_end = |s: &Step| *s == Step::Item || (moves || how == How::Take) && matches!(s, Step::Deref(_));
        if let Some(end) = place.path.iter().position(is_end) {
            place.path.truncate(end);
        }
        let mut how = how;
        // One borrow of `order` instead of one of it and one of `order.items`.
        all.retain(|(other, p, _)| {
            let overlaps = p.local == place.local && p.path.iter().zip(&place.path).all(|(a, b)| a == b);
            if overlaps {
                place.path.truncate(p.path.len());
                how = if *other > how { *other } else { how };
            }
            !overlaps
        });
        all.push((how, place, node.span.clone()));
    }
    all
}
