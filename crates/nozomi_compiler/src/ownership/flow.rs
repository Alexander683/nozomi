//! What was moved before each step, and which borrows are used after it.

use super::graph::{Act, Body, Capture, From, Graph, Local, Node, Place, Step};
use crate::ast::Span;
use crate::check::CheckError;
use crate::core::Lending;
use crate::fix::{Applies, Fix};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Borrows, by the step that makes them.
type Borrows = BTreeSet<usize>;

#[derive(Clone, Default, PartialEq)]
struct State {
    /// The steps that moved something that hasn't got a new value since.
    moved: BTreeSet<usize>,
    /// The borrows that each variable can hold.
    holds: BTreeMap<usize, Borrows>,
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Look,
    Change,
    /// A new value, whatever the old one was.
    Replace,
}

pub fn errors(graph: &Graph) -> Vec<CheckError> {
    graph.bodies.iter().flat_map(|body| Flow::new(&graph.locals, body).errors()).collect()
}

/// Every `x.clone` that is the last use of `x`.
pub fn needless_clones(graph: &Graph) -> Vec<CheckError> {
    graph.bodies.iter().flat_map(|body| Flow::new(&graph.locals, body).needless_clones()).collect()
}

/// Which of the borrows that a function gets it returns, and which it keeps.
pub fn lending(graph: &Graph) -> Lending {
    let body = graph.bodies.last().expect("the function's own body");
    let flow = Flow::new(&graph.locals, body);
    let origin = |b: &usize| {
        let of = flow.borrowed(*b).0.local;
        graph.origins.iter().find(|o| o.0 == of).map(|o| (o.1, o.2))
    };
    let mut lending = Lending::default();
    for (node, state) in body.nodes.iter().zip(flow.states()) {
        let Some(state) = state else { continue };
        if let Act::Return(value) = node.act {
            lending.returned.extend(state.held(value).iter().filter_map(origin));
        }
        for &(value, into, _) in graph.origins.iter().filter(|o| !o.2) {
            let kept = state.held(value).iter().filter_map(origin).collect::<Vec<_>>();
            lending.kept.extend(kept.into_iter().filter(|k| k.0 != into).map(|(from, inside)| (into, from, inside)));
        }
    }
    lending
}

struct Flow<'a> {
    locals: &'a [Local],
    nodes: &'a [Node],
    captures: &'a [Capture],
    /// The variables from outside a closure that can hold borrows. What they
    /// hold lasts longer than the closure.
    outside: BTreeSet<usize>,
    before: Vec<Vec<usize>>,
    /// The variables whose borrows are used after each step.
    used_after: Vec<BTreeSet<usize>>,
    /// The variables whose `drop` still runs after each step.
    dropped_after: Vec<BTreeSet<usize>>,
    errors: Vec<CheckError>,
    reported: HashSet<(usize, usize)>,
}

impl<'a> Flow<'a> {
    fn new(locals: &'a [Local], Body { nodes, captures }: &'a Body) -> Flow<'a> {
        let mut before = vec![Vec::new(); nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            node.next.iter().for_each(|&n| before[n].push(i));
        }
        let used_after = vec![BTreeSet::new(); nodes.len()];
        let dropped_after = used_after.clone();
        let outside = captures.iter().map(|c| c.place.local).filter(|&l| locals[l].holds).collect();
        let (errors, reported) = (Vec::new(), HashSet::new());
        Flow { locals, nodes, captures, outside, before, used_after, dropped_after, errors, reported }
    }

    fn errors(mut self) -> Vec<CheckError> {
        self.find_uses();
        let states = self.states();
        let returned = self.returned(&states);
        for (i, state) in states.iter().enumerate() {
            if let Some(state) = state {
                self.check_kept(state);
                if !self.nodes[i].is_inside {
                    self.check(i, state, &returned);
                }
            }
        }
        // Last, because the errors above say more about the same borrow.
        states.iter().flatten().for_each(|state| self.check_unwound(state));
        self.errors
    }

    fn needless_clones(mut self) -> Vec<CheckError> {
        if self.nodes.iter().all(|n| n.clone_until.is_none()) {
            return Vec::new();
        }
        self.find_uses();
        let states = self.states();
        let mut found = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let (Some(end), Act::Borrow { place, .. }, Some(state)) = (node.clone_until, &node.act, &states[i]) else {
                continue;
            };
            // In a generic function, a copy of a number says nothing about the rest.
            let is_own = self.locals[place.local].moves
                && self.nodes.iter().any(|n| matches!(n.act, Act::Start(l) if l == place.local));
            let is_borrowed = self.used_later(i, state).iter().any(|&b| self.borrowed(b).0.local == place.local);
            let (span, name) = (&node.span, &self.locals[place.local].name);
            if name.is_none() || !place.path.is_empty() || !is_own || is_borrowed || span.end >= end {
                continue;
            }
            if !self.is_used_after(i, place.local) {
                let message = format!("{} isn't used after this, so it needs no copy", self.name(place));
                found.push(CheckError {
                    help: Some("leave out the `.clone`".into()),
                    fix: Fix::replace(Applies::Machine, span.end..end, ""),
                    ..CheckError::new("needless-clone", &(span.start..end), message)
                });
            }
        }
        found
    }

    fn is_used_after(&self, step: usize, local: usize) -> bool {
        let mut work = self.nodes[step].next.clone();
        let mut seen = HashSet::new();
        while let Some(i) = work.pop() {
            if !seen.insert(i) {
                continue;
            }
            let act = &self.nodes[i].act;
            let is_part_of_it = matches!(act, Act::Write(p) if p.local == local && !p.path.is_empty());
            if is_part_of_it || uses(act).contains(&local) {
                return true;
            }
            if starts_over(act) != Some(local) {
                work.extend(&self.nodes[i].next);
            }
        }
        false
    }

    // ------------------------------------------------------------- facts

    fn find_uses(&mut self) {
        self.used_after = self.after(|act| {
            let uses = uses(act).into_iter();
            uses.filter(|&l| self.locals[l].holds).collect()
        });
        self.dropped_after = self.after(|act| {
            let gone = starts_over(act).into_iter();
            gone.filter(|&l| !matches!(act, Act::Hold { .. }) && !self.locals[l].drops.is_empty()).collect()
        });
    }
    /// The variables that these steps use, before each has a new value.
    fn after(&self, uses: impl Fn(&Act) -> Vec<usize>) -> Vec<BTreeSet<usize>> {
        let mut after = vec![BTreeSet::new(); self.nodes.len()];
        let mut work: Vec<usize> = (0..self.nodes.len()).collect();
        while let Some(i) = work.pop() {
            let mut used = after[i].clone();
            if let Some(new) = starts_over(&self.nodes[i].act) {
                used.remove(&new);
            }
            used.extend(uses(&self.nodes[i].act));
            for &b in &self.before[i] {
                let known = after[b].len();
                after[b].extend(&used);
                if after[b].len() > known {
                    work.push(b);
                }
            }
        }
        after
    }

    /// The state before each step that can be reached.
    fn states(&self) -> Vec<Option<State>> {
        let mut states: Vec<Option<State>> = vec![None; self.nodes.len()];
        states[0] = Some(State::default());
        let mut work = vec![0];
        while let Some(i) = work.pop() {
            let mut state = states[i].clone().expect("only reached steps are in `work`");
            self.step(i, &mut state);
            let next = &self.nodes[i].next;
            for (n, &to) in next.iter().enumerate() {
                let is_new = match &mut states[to] {
                    Some(old) => old.join(&state),
                    empty => {
                        *empty = Some(if n + 1 == next.len() { std::mem::take(&mut state) } else { state.clone() });
                        true
                    }
                };
                if is_new {
                    work.push(to);
                }
            }
        }
        states
    }

    fn step(&self, i: usize, state: &mut State) {
        match &self.nodes[i].act {
            Act::Move(place) => {
                state.moved.insert(i);
                if place.path.is_empty() && !self.outside.contains(&place.local) {
                    state.holds.remove(&place.local);
                }
            }
            Act::Write(place) => {
                state.moved.retain(|&m| !self.moved_place(m).is_in(place));
                self.forget(state, |at| at.is_in(place) && has_reference(&at.path[place.path.len()..]));
                if place.path.is_empty() && !self.outside.contains(&place.local) {
                    state.holds.remove(&place.local);
                }
            }
            Act::Borrow { to, place, .. } => {
                let mut held = self.kept_by(state, place);
                held.insert(i);
                state.holds.entry(*to).or_default().extend(held);
            }
            Act::Load { to, place } => {
                let held = self.borrows_in(state, place, 0);
                state.holds.entry(*to).or_default().extend(held);
            }
            Act::Hold { to, from } => {
                let held = self.all_from(state, from);
                state.holds.insert(*to, held);
            }
            Act::Store { into, from } => {
                let held = self.all_from(state, from);
                self.add_behind(state, *into, &held);
            }
            Act::StoreAt { into, from } => {
                let held = state.held(*from);
                self.add_at(state, into, &held);
            }
            Act::Give { to, param, from } => {
                let held = self.all_from(state, from);
                for b in self.reached(*to, state, Borrows::new()) {
                    let local = self.borrowed(b).0.local;
                    if self.locals[local].given == Some(*param) {
                        state.holds.entry(local).or_default().extend(&held);
                    }
                }
            }
            Act::Start(local) | Act::End(local) => {
                state.holds.remove(local);
                state.moved.retain(|&m| self.moved_place(m).local != *local);
                self.forget(state, |at| at.local == *local);
            }
            Act::Read(_) | Act::Change(_) | Act::Use(_) | Act::Wait(_) | Act::Return(_) | Act::Nothing => {}
        }
    }

    /// Drop the borrows of places that are no longer what they were.
    fn forget(&self, state: &mut State, is_gone: impl Fn(&Place) -> bool) {
        for held in state.holds.values_mut() {
            held.retain(|&b| !is_gone(self.borrowed(b).0));
        }
    }
    fn add_behind(&self, state: &mut State, reference: usize, held: &Borrows) {
        let (mut work, mut seen) = (vec![reference], BTreeSet::new());
        while let Some(reference) = work.pop() {
            for b in state.held(reference).into_iter().filter(|&b| seen.insert(b)).collect::<Vec<_>>() {
                let place = self.borrowed(b).0;
                if self.leads_on(state, place) {
                    work.push(place.local);
                } else {
                    state.holds.entry(place.local).or_default().extend(held);
                }
            }
        }
    }
    fn add_at(&self, state: &mut State, place: &Place, held: &Borrows) {
        if self.leads_on(state, place) {
            self.add_behind(state, place.local, held);
        } else {
            state.holds.entry(place.local).or_default().extend(held);
        }
    }
    /// What `*all` is can hold more, and not the reference `all`.
    fn leads_on(&self, state: &State, place: &Place) -> bool {
        place.is_behind_reference() && !state.held(place.local).is_empty()
    }

    fn moved_place(&self, step: usize) -> &'a Place {
        let Act::Move(place) = &self.nodes[step].act else { unreachable!() };
        place
    }
    /// What a borrow is of, and whether it is a `&mut`.
    fn borrowed(&self, step: usize) -> (&'a Place, bool) {
        let Act::Borrow { place, mutable, .. } = &self.nodes[step].act else { unreachable!() };
        (place, *mutable)
    }

    fn all_from(&self, state: &State, from: &[From]) -> Borrows {
        let each = from.iter().flat_map(|f| match f {
            From::Same(l) => state.held(*l),
            From::Inside(l) => self.inside(state, &state.held(*l), 0),
        });
        each.collect()
    }
    /// The borrows in what these borrows are of.
    fn inside(&self, state: &State, borrows: &Borrows, depth: usize) -> Borrows {
        let of = |&b: &usize| match &self.nodes[b].act {
            Act::Borrow { place, carries: true, .. } if depth < 8 => self.borrows_in(state, place, depth + 1),
            _ => Borrows::new(),
        };
        borrows.iter().flat_map(of).collect()
    }
    /// The borrows that the value in a place holds.
    fn borrows_in(&self, state: &State, place: &Place, depth: usize) -> Borrows {
        let mut held = state.held(place.local);
        for step in &place.path {
            if let Step::Deref(_) = step {
                held = self.inside(state, &held, depth);
            }
        }
        held
    }
    /// The borrows that a borrow of this place needs: `&(*r).name` can't last
    /// longer than `r` does.
    fn kept_by(&self, state: &State, place: &Place) -> Borrows {
        let mut kept = Borrows::new();
        for (i, step) in place.path.iter().enumerate().rev() {
            if let Step::Deref(mutable) = step {
                let reference = Place { local: place.local, path: place.path[..i].to_vec() };
                kept.extend(self.borrows_in(state, &reference, 0));
                if !mutable {
                    break;
                }
            }
        }
        kept
    }

    /// Borrows that the function returns, on any of its ways out. To `rustc`
    /// they last from where they are made until every way out.
    fn returned(&self, states: &[Option<State>]) -> Vec<Borrows> {
        let mut returned = Borrows::new();
        for (node, state) in self.nodes.iter().zip(states) {
            if let (Act::Return(value), Some(state)) = (&node.act, state) {
                returned.extend(state.held(*value).iter().filter(|&&b| self.borrowed(b).0.is_behind_reference()));
            }
        }
        let mut at = vec![Borrows::new(); self.nodes.len()];
        for b in returned {
            let place = self.borrowed(b).0;
            let mut work = self.nodes[b].next.clone();
            while let Some(i) = work.pop() {
                let is_gone = match &self.nodes[i].act {
                    Act::Write(p) => place.is_in(p) && has_reference(&place.path[p.path.len()..]),
                    Act::Start(l) | Act::End(l) => *l == place.local,
                    _ => false,
                };
                if at[i].insert(b) && !is_gone {
                    work.extend(&self.nodes[i].next);
                }
            }
        }
        at
    }

    // ------------------------------------------------------------- checks

    fn check(&mut self, i: usize, state: &State, returned: &[Borrows]) {
        let act = &self.nodes[i].act;
        match act {
            Act::Read(p) | Act::Move(p) | Act::Borrow { place: p, .. } | Act::Change(p) => {
                self.check_moved(i, p, state, |m, p| m.is_in(p) || p.is_in(m))
            }
            Act::Write(p) => self.check_moved(i, p, state, |m, p| p.is_in(m) && p != m),
            Act::Return(value) => self.check_returned(i, *value, state),
            Act::Wait(locks) => self.check_locks(i, locks, state),
            _ => {}
        }
        let (place, how) = match act {
            Act::Read(p) | Act::Borrow { place: p, mutable: false, .. } => (p.clone(), Use::Look),
            Act::Move(p) | Act::Borrow { place: p, .. } | Act::Change(p) => (p.clone(), Use::Change),
            Act::Write(p) => (p.clone(), Use::Replace),
            Act::End(l) => (Place { local: *l, path: vec![] }, Use::Replace),
            _ => return,
        };
        let mut borrows = self.used_later(i, state);
        borrows.extend(&returned[i]);
        for b in borrows {
            let (of, mutable) = self.borrowed(b);
            if b == i || how == Use::Look && !mutable || !conflicts(of, &place, how) {
                continue;
            }
            if !self.reported.insert((b, place.local)) {
                continue;
            }
            match act {
                Act::End(_) => {
                    let mut dropped = self.dropped_after[i].difference(&self.used_after[i]);
                    let user = dropped.find(|&&l| self.reached(l, state, Borrows::new()).contains(&b));
                    self.outlives(b, &place, user.copied())
                }
                _ => self.conflict(i, b, &place, how),
            }
        }
    }

    /// The borrows that something can still use after this step.
    fn used_later(&self, i: usize, state: &State) -> Borrows {
        let new = match &self.nodes[i].act {
            Act::Borrow { to, .. } => Some(*to),
            act => starts_over(act),
        };
        let dropped = self.dropped_after[i].iter().filter(|&&l| !self.has_no_drops(l, state));
        let used = self.used_after[i].iter().chain(dropped).chain(&self.outside).filter(|&&l| Some(l) != new);
        used.fold(Borrows::new(), |all, &local| self.reached(local, state, all))
    }
    /// What a variable holds, and what is held by what it leads to.
    fn reached(&self, local: usize, state: &State, mut all: Borrows) -> Borrows {
        let mut more = state.held(local);
        while !more.is_empty() {
            let inside = self.inside(state, &more, 0);
            all.extend(&more);
            more = inside.difference(&all).copied().collect();
        }
        all
    }
    /// Is every part with a `drop` moved out of it?
    fn has_no_drops(&self, local: usize, state: &State) -> bool {
        let is_moved = |part: &Place| state.moved.iter().any(|&m| part.is_in(self.moved_place(m)));
        self.locals[local].drops.iter().all(is_moved)
    }

    /// Another task that wants the lock would stop the thread for ever.
    fn check_locks(&mut self, i: usize, locks: &[usize], state: &State) {
        let is_moved = |l: usize| state.moved.iter().any(|&m| *self.moved_place(m) == Place { local: l, path: vec![] });
        if locks.iter().any(|&l| !is_moved(l)) {
            self.errors.push(CheckError {
                help: Some("let it go first: `drop` it, or use it in a function that doesn't wait".into()),
                ..CheckError::new("lock-while-waiting", &self.nodes[i].span, "a lock can't be held during an `await`")
            });
        }
    }

    fn check_moved(&mut self, i: usize, place: &Place, state: &State, overlaps: impl Fn(&Place, &Place) -> bool) {
        for &m in &state.moved {
            if overlaps(self.moved_place(m), place) && self.reported.insert((m, usize::MAX)) {
                let message = format!("{} was moved, so it can't be used here", self.name(place));
                let e = CheckError {
                    notes: self.note(m, i, "it was moved here"),
                    help: Some("copy it with `.clone` where it is moved, or borrow it instead".into()),
                    fix: self.copied(m),
                    ..CheckError::new("use-after-move", &self.nodes[i].span, message)
                };
                self.errors.push(e);
                return;
            }
        }
    }

    /// `eat names` with `names.clone`. A closure takes a variable without
    /// naming it alone: `Fix::fits` finds that out from the text.
    fn copied(&self, step: usize) -> Option<Fix> {
        let place = self.moved_place(step);
        let name = self.name(place);
        Fix::replace(Applies::Maybe, self.nodes[step].span.clone(), format!("{}.clone", name.trim_matches('`')))
    }

    fn check_returned(&mut self, i: usize, value: usize, state: &State) {
        let is_own = |l: usize| self.nodes.iter().any(|n| matches!(n.act, Act::Start(s) if s == l));
        for b in state.held(value) {
            let (place, _) = self.borrowed(b);
            if !place.is_behind_reference() && is_own(place.local) && self.reported.insert((b, place.local)) {
                let mut e = self.too_short(place, &self.nodes[i].span);
                e.notes = self.note(b, i, "it is borrowed here");
                self.errors.push(e);
            }
        }
    }

    /// A variable from outside keeps what a closure stores in it, also when the
    /// closure and what it has are gone, or when it runs again.
    fn check_kept(&mut self, state: &State) {
        for b in self.outside.iter().flat_map(|&l| state.held(l)) {
            let (place, _) = self.borrowed(b);
            let is_short = self.captures.iter().any(|c| c.is_short && place.is_in(&c.place));
            if is_short && !place.path.contains(&Step::Deref(false)) && self.reported.insert((b, place.local)) {
                let help =
                    "a borrow of what a `fun` changes or owns lasts for one call: store a copy made with `.clone`";
                let e = self.too_short(place, &self.nodes[b].span);
                self.errors.push(CheckError { help: Some(help.into()), ..e });
            }
        }
    }

    /// A panic runs each `drop` too, the last variable first. So one that uses
    /// a borrow can't hold it for a while either.
    fn check_unwound(&mut self, state: &State) {
        let users = (0..self.locals.len()).filter(|&l| self.locals[l].drops_all);
        for user in users.collect::<Vec<_>>() {
            if !state.holds.contains_key(&user) || self.outside.contains(&user) || self.has_no_drops(user, state) {
                continue;
            }
            for b in self.reached(user, state, Borrows::new()) {
                let (place, _) = self.borrowed(b);
                let is_later = place.local > user && self.locals[place.local].has_end;
                if is_later && !place.is_behind_reference() && self.reported.insert((b, place.local)) {
                    self.outlives(b, &Place { local: place.local, path: vec![] }, Some(user));
                }
            }
        }
    }

    /// `user` is what still uses the borrow in its `drop`.
    fn outlives(&mut self, borrow: usize, place: &Place, user: Option<usize>) {
        let mut e = self.too_short(place, &self.nodes[borrow].span);
        if let (Some(user), Some(_)) = (user, &self.locals[place.local].name) {
            let (user, name) = (self.name(&Place { local: user, path: vec![] }), self.name(place));
            e.help =
                Some(format!("{user} was made before {name}, and its `drop` still uses {name}: make {name} first"));
        }
        self.errors.push(e);
    }
    fn too_short(&self, place: &Place, span: &Span) -> CheckError {
        let message = format!("{} doesn't live long enough for this borrow", self.name(place));
        let mut e = CheckError::new("borrow-outlives-value", span, message);
        let local = &self.locals[place.local];
        if local.is_part {
            e.help = Some("give the part a name first, as in `let part = &xs[1..]`, or copy it with `.clone`".into());
        } else if local.name.is_none() {
            e.help = Some("give the value a name first, in a `let` of its own".into());
        }
        e
    }

    fn conflict(&mut self, i: usize, borrow: usize, place: &Place, how: Use) {
        let name = self.name(place);
        let message = match how {
            Use::Look => format!("{name} is still borrowed with `&mut`, so it can't be used here"),
            _ => format!("{name} is still borrowed, so it can't be changed or moved here"),
        };
        let e = CheckError {
            notes: self.note(borrow, i, "it is borrowed here"),
            help: Some("finish using the borrow first, or copy what you need with `.clone`".into()),
            ..CheckError::new("borrow-conflict", &self.nodes[i].span, message)
        };
        self.errors.push(e);
    }

    fn note(&self, step: usize, at: usize, text: &str) -> Vec<(Span, String)> {
        let span = &self.nodes[step].span;
        let is_same = *span == self.nodes[at].span;
        if is_same {
            vec![]
        } else {
            vec![(span.clone(), text.to_string())]
        }
    }

    /// `order.items`, as far as it has names.
    fn name(&self, place: &Place) -> String {
        let local = &self.locals[place.local];
        let Some(name) = &local.name else {
            return if local.is_part { "this part of a Vector" } else { "this value" }.into();
        };
        let mut name = name.clone();
        for step in &place.path {
            match step {
                Step::Field(f) if !f.contains('.') => name = format!("{name}.{f}"),
                Step::Deref(_) => {}
                _ => break,
            }
        }
        format!("`{name}`")
    }
}

impl State {
    fn held(&self, local: usize) -> Borrows {
        self.holds.get(&local).cloned().unwrap_or_default()
    }
    /// Add what is known on another way here. Was anything new?
    fn join(&mut self, other: &State) -> bool {
        let known = self.moved.len();
        self.moved.extend(&other.moved);
        let mut is_new = self.moved.len() > known;
        for (local, held) in &other.holds {
            let own = self.holds.entry(*local).or_default();
            let known = own.len();
            own.extend(held);
            is_new |= own.len() > known;
        }
        is_new
    }
}

impl Place {
    /// `order.items` is in `order`, and in itself.
    pub fn is_in(&self, other: &Place) -> bool {
        self.local == other.local && self.path.starts_with(&other.path)
    }
}

fn has_reference(path: &[Step]) -> bool {
    path.iter().any(|s| matches!(s, Step::Deref(_)))
}

/// Does using `place` this way disturb a borrow of `of`?
fn conflicts(of: &Place, place: &Place, how: Use) -> bool {
    if of.local != place.local {
        return false;
    }
    for (a, b) in of.path.iter().zip(&place.path) {
        if *a == Step::Item || *b == Step::Item {
            return true;
        }
        if a != b {
            return false;
        }
    }
    // What a reference leads to stays when the reference itself goes.
    let rest = of.path.get(place.path.len()..).unwrap_or_default();
    match how {
        Use::Replace => !has_reference(rest),
        _ => !rest.contains(&Step::Deref(false)),
    }
}

/// The variable whose borrows this step replaces.
fn starts_over(act: &Act) -> Option<usize> {
    match act {
        Act::Hold { to: local, .. } | Act::Start(local) | Act::End(local) => Some(*local),
        Act::Write(place) if place.path.is_empty() => Some(place.local),
        _ => None,
    }
}

fn uses(act: &Act) -> Vec<usize> {
    let of = |f: &From| match f {
        From::Same(l) | From::Inside(l) => *l,
    };
    match act {
        Act::Read(p) | Act::Move(p) | Act::Change(p) | Act::Borrow { place: p, .. } | Act::Load { place: p, .. } => {
            vec![p.local]
        }
        Act::Write(p) if p.is_behind_reference() => vec![p.local],
        Act::Hold { from, .. } => from.iter().map(of).collect(),
        Act::Store { into: to, from } | Act::Give { to, from, .. } => from.iter().map(of).chain([*to]).collect(),
        Act::StoreAt { into, from } if into.is_behind_reference() => vec![*from, into.local],
        Act::StoreAt { from, .. } | Act::Use(from) | Act::Return(from) => vec![*from],
        Act::Write(_) | Act::Start(_) | Act::End(_) | Act::Wait(_) | Act::Nothing => vec![],
    }
}
