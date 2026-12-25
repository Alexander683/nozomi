//! `await`, tasks, and what runs futures side by side (D285-D291).

use super::*;

/// The number at the end of a variable's name: a later variable has a larger
/// one.
pub(super) fn number(core: &str) -> usize {
    core.trim_end_matches('_').rsplit_once('_').and_then(|p| p.1.parse().ok()).unwrap_or(0)
}

impl<'a> Lowerer<'a> {
    pub(super) fn awaited(&mut self, x: Expr, span: &Span) -> Expr {
        let of = x.ty.strip().clone();
        let Ty::Future(t) = &of else {
            self.unsupported(span, "this `await`");
            return unit(span);
        };
        let x = self.own_as(x, &of);
        ex(Kind::Await(bx(x)), (**t).clone(), span)
    }

    /// `Task.scope fun tasks -> …`
    pub(super) fn task_scope(&mut self, f: &Arg<'a>, ty: Ty, span: &Span) -> Expr {
        let Ty::Future(result) = &ty else { return unit(span) };
        let Arg::Ast(ast::Expr { kind: ExprKind::Closure { params, body, .. }, .. }) = f else {
            self.unsupported(span, "a `Task.scope` without a `fun`");
            return unit(span);
        };
        let error = if let Ty::Result(_, e) = &**result { (**e).clone() } else { Ty::Unit };
        let of = Ty::Tasks(bx(error));
        let name = self.fresh("scope");
        self.cx.vars.insert(name.clone(), Var { ty: of, mutable: true, param: None });
        self.cx.ret.push((**result).clone());
        let body = self.scoped(|l| {
            let there = l.local(&name, span);
            let value = l.borrow_mut(there);
            let pat = l.pat(&params[0], &value.ty.clone());
            let body = l.tail(body, result);
            let ty = body.ty.clone();
            ex(Kind::Block(vec![Stmt::Let { pat, value, else_: None }], Some(bx(body))), ty, span)
        });
        self.cx.ret.pop();
        ex(Kind::Scope(name, bx(body)), ty, span)
    }

    /// `tasks.spawn (serve socket)`. The task takes along what the scope made,
    /// and borrows what is from outside.
    pub(super) fn spawn(&mut self, tasks: Expr, name: &str, future: &Arg<'a>, span: &Span) -> Expr {
        let made_after = root(&tasks).map(number);
        let future = self.arg(future, None);
        let of = future.ty.strip().clone();
        let future = self.own_as(future, &of);
        let future = self.kept(future, made_after);
        let can_fail = matches!(&of, Ty::Future(t) if matches!(**t, Ty::Result(..)));
        let how = match name {
            _ if !can_fail => "tasks.spawn",
            "spawn" => "tasks.spawn_fallible",
            _ => "tasks.spawn_isolated",
        };
        let mut args = vec![self.borrow_mut(tasks), future];
        if let ("tasks.spawn_isolated", Ty::Future(result)) = (how, &of) {
            let Ty::Result(_, e) = &**result else { unreachable!("it can fail") };
            args.push(self.log_line(e, span));
        }
        ex(Kind::Std(how, args), Ty::Unit, span)
    }

    /// `fun e -> "a task failed: #{e}"`
    fn log_line(&mut self, e: &Ty, span: &Span) -> Expr {
        let name = self.fresh("e");
        self.cx.vars.insert(name.clone(), Var { ty: e.clone(), mutable: false, param: None });
        let shown = self.local(&name, span);
        let shown = self.displayed(shown);
        let text = ex(Kind::Format(vec![Part::Text("a task failed: ".into()), Part::Hole(shown, None)]), Ty::Str, span);
        let ty = Ty::Fn(vec![e.clone()], bx(Ty::Str));
        ex(Kind::Closure { params: vec![(name, e.clone())], body: bx(text), moves: false }, ty, span)
    }

    /// `within`, `join`, `join_all`, `try_join` and `race`.
    pub(super) fn together(&mut self, name: &str, args: Args<'a>, ty: Ty, span: &Span) -> Expr {
        let mut xs = Vec::new();
        for (_, a) in &args {
            let x = self.arg(a, None);
            let of = x.ty.strip().clone();
            xs.push(self.own_as(x, &of));
        }
        // What the futures give can hold borrows, which `ty` doesn't have.
        let given: Vec<Ty> =
            xs.iter().filter_map(|x| if let Ty::Future(t) = &x.ty { Some((**t).clone()) } else { None }).collect();
        let (name, ty) = match (name, given.as_slice()) {
            ("within", [_]) => {
                let time = xs[0].clone();
                let nanos = ex(Kind::Field(bx(time), "nanos".into()), Ty::Int("u64"), span);
                xs[0] = ex(Kind::Copy(bx(nanos)), Ty::Int("u64"), span);
                ("within", xs[1].ty.clone())
            }
            ("race", [..]) => ("race", xs[0].ty.clone()),
            ("join", [a, b]) => ("join", Ty::Future(bx(Ty::Tuple(vec![a.clone(), b.clone()])))),
            ("try_join", [Ty::Result(a, e), Ty::Result(b, _)]) => {
                let both = Ty::Tuple(vec![(**a).clone(), (**b).clone()]);
                ("try_join", Ty::Future(bx(Ty::Result(bx(both), e.clone()))))
            }
            _ => {
                let given = if let Ty::Vector(t) = &xs[0].ty { &**t } else { &ty };
                let given = if let Ty::Future(t) = given { Some(Ty::Future(bx(Ty::Vector(t.clone())))) } else { None };
                ("join_all", given.unwrap_or(ty))
            }
        };
        ex(Kind::Std(name, xs), ty, span)
    }

    /// A future that is used after this statement: it takes along the values
    /// that nothing else has, and the variables that were `made_after` this one.
    pub(super) fn kept(&mut self, mut x: Expr, made_after: Option<usize>) -> Expr {
        let span = x.span.clone();
        // A result that borrows one of those values would lose it.
        let lends = matches!(&x.ty, Ty::Future(t) if self.holds(t));
        if let Kind::Call(_, xs) = &mut x.kind {
            xs.iter_mut().for_each(written_borrow);
        }
        match &mut x.kind {
            Kind::Block(_, Some(last)) => {
                let future = std::mem::replace(last, bx(unit(&span)));
                *last = bx(self.kept(*future, made_after));
                x
            }
            Kind::Std("within" | "join" | "try_join" | "race", xs) => {
                for x in xs {
                    let part = std::mem::replace(x, unit(&span));
                    *x = if matches!(part.ty, Ty::Future(_)) { self.kept(part, made_after) } else { part };
                }
                x
            }
            Kind::Call(_, xs) if !lends && xs.iter().any(|x| is_taken(x, made_after)) => {
                let mut values = Vec::new();
                for x in xs {
                    let given = std::mem::replace(x, unit(&span));
                    let name = self.fresh("kept");
                    let (at, ty) = (given.span.clone(), given.ty.clone());
                    if !is_taken(&given, made_after) {
                        *x = ex(Kind::Move(bx(ex(Kind::Local(name.clone()), ty.clone(), &at))), ty, &at);
                        values.push((name, given));
                        continue;
                    }
                    let Kind::Ref(value) = given.kind else { unreachable!("checked by `is_taken`") };
                    let of = value.ty.clone();
                    let value = if is_place(&value) { ex(Kind::Move(value), of.clone(), &at) } else { *value };
                    *x = ex(Kind::Ref(bx(ex(Kind::Local(name.clone()), of, &at))), ty, &at);
                    values.push((name, value));
                }
                let ty = x.ty.clone();
                ex(Kind::Keeping(values, bx(x)), ty, &span)
            }
            _ => x,
        }
    }
}

/// `f &x` is `f x` (D256): both lend `x` itself.
fn written_borrow(x: &mut Expr) {
    let Kind::Ref(value) = &mut x.kind else { return };
    if let Kind::Deref(again) = &mut value.kind {
        if let Kind::Ref(place) = &mut again.kind {
            *value = std::mem::replace(place, bx(unit(&x.span)));
        }
    }
}

/// Is it lent a value that is gone before the future is done?
fn is_taken(x: &Expr, made_after: Option<usize>) -> bool {
    let Kind::Ref(value) = &x.kind else { return false };
    match &value.kind {
        Kind::Str(_) => false,
        _ if matches!(value.ty, Ty::Fn(..)) => false,
        Kind::Local(name) => made_after.is_some_and(|n| number(name) > n),
        _ => !is_place(value),
    }
}
