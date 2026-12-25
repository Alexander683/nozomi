//! The names an expression uses.

use super::*;

/// The names an expression mentions, for finding what a local function
/// captures.
pub fn names_in(e: &Expr, names: &mut Vec<String>) {
    refs_expr(e, names, &mut Vec::new());
}

/// Names and member names an expression mentions, for the call graph.
pub(super) fn refs_expr(e: &Expr, names: &mut Vec<String>, members: &mut Vec<String>) {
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
        ExprKind::Unary(_, a) | ExprKind::Dyn(a) | ExprKind::Move(a) | ExprKind::Unsafe(a) | ExprKind::Await(a) => {
            refs_expr(a, names, members)
        }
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

pub(crate) fn refs_stmt(s: &Stmt, names: &mut Vec<String>, members: &mut Vec<String>) {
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
