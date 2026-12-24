//! Which cases a `match` leaves out.

use super::*;

/// A pattern reduced to what exhaustiveness needs.
#[derive(Clone, Debug)]
pub(super) enum SPat {
    Wild,
    /// A constructor: a variant, `true`/`false`, a tuple, a list of a fixed
    /// length, or a literal (`Lit`).
    Ctor(String, Vec<SPat>),
    Lit,
    /// `[a, .., b]`: at least `before + after` items.
    SliceRest(Vec<SPat>, Vec<SPat>),
    Or(Vec<SPat>),
}

pub(super) fn expand_or(p: &SPat) -> Vec<SPat> {
    match p {
        SPat::Or(alts) => alts.iter().flat_map(expand_or).collect(),
        other => vec![other.clone()],
    }
}

impl<'a> Checker<'a> {
    pub(super) fn simplify(&self, p: &Pat) -> SPat {
        match &p.kind {
            PatKind::Wild | PatKind::Bind { .. } => SPat::Wild,
            PatKind::Unit => SPat::Ctor("()".into(), vec![]),
            PatKind::As(inner, _) => self.simplify(inner),
            PatKind::Or(alts) => SPat::Or(alts.iter().map(|a| self.simplify(a)).collect()),
            PatKind::Lit(e) => match &e.kind {
                ExprKind::Bool(b) => SPat::Ctor(b.to_string(), vec![]),
                _ => SPat::Lit,
            },
            PatKind::Tuple(items) => {
                SPat::Ctor(format!("({})", items.len()), items.iter().map(|i| self.simplify(i)).collect())
            }
            PatKind::Variant { name, args, record } => {
                if let Some((fields, _)) = record {
                    // Record payloads: order the sub-patterns as declared.
                    let decl = self
                        .enums
                        .values()
                        .flat_map(|e| e.variants.iter())
                        .filter(|v| &v.name == name)
                        .filter_map(|v| v.record.clone())
                        .find(|names| fields.iter().all(|(f, _)| names.contains(f)));
                    if let Some(decl) = decl {
                        let subs = decl
                            .iter()
                            .map(|d| {
                                fields.iter().find(|(f, _)| f == d).map(|(_, p)| self.simplify(p)).unwrap_or(SPat::Wild)
                            })
                            .collect();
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
    pub(super) fn ctors(&mut self, t: &Ty, column: &[SPat]) -> Option<Vec<(String, Vec<Ty>)>> {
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
                let vs: Vec<(String, Vec<Type>)> =
                    info.variants.iter().map(|v| (v.name.clone(), v.payload.clone())).collect();
                let map: HashMap<String, Ty> = params.into_iter().zip(args.iter().cloned()).collect();
                let span = 0..0;
                Some(
                    vs.into_iter()
                        .map(|(name, ps)| (name, ps.iter().map(|p| self.conv_type(p, &map, &span)).collect()))
                        .collect(),
                )
            }
            _ => None,
        }
    }

    /// A value the rows don't match, written as a pattern, or None.
    pub(super) fn missing(&mut self, rows: &[Vec<SPat>], tys: &[Ty]) -> Option<Vec<String>> {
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
                    let default: Vec<Vec<SPat>> =
                        rows.iter().filter(|r| matches!(r[0], SPat::Wild)).map(|r| r[1..].to_vec()).collect();
                    let w = self.missing(&default, &tys[1..])?;
                    let (name, arg_tys) = ctors.iter().find(|(n, _)| !used(n)).unwrap();
                    let args = vec!["_".to_string(); arg_tys.len()];
                    let mut out = vec![self.show_ctor(&t, name, &args, max_len)];
                    out.extend(w);
                    return Some(out);
                }
                for (name, arg_tys) in ctors {
                    let arity = arg_tys.len();
                    let spec: Vec<Vec<SPat>> =
                        rows.iter().filter_map(|r| specialize(r, &name, arity, max_len)).collect();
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
                let default: Vec<Vec<SPat>> =
                    rows.iter().filter(|r| matches!(r[0], SPat::Wild)).map(|r| r[1..].to_vec()).collect();
                let w = self.missing(&default, &tys[1..])?;
                let mut out = vec!["_".to_string()];
                out.extend(w);
                Some(out)
            }
        }
    }

    pub(super) fn show_ctor(&self, t: &Ty, name: &str, args: &[String], max_len: usize) -> String {
        let wrap = |a: &String| {
            if a.contains(' ') && !a.starts_with('(') && !a.starts_with('[') {
                format!("({a})")
            } else {
                a.clone()
            }
        };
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
                if args.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {}", args.iter().map(wrap).collect::<Vec<_>>().join(" "))
                }
            }
            _ => {
                if args.is_empty() {
                    if name == "_" {
                        name.to_string()
                    } else {
                        format!(".{name}")
                    }
                } else {
                    format!(".{name} {}", args.iter().map(wrap).collect::<Vec<_>>().join(" "))
                }
            }
        }
    }
}

/// The rows that match constructor `name` (of `arity` arguments), with
/// its arguments in place of the first column.
pub(super) fn specialize(row: &[SPat], name: &str, arity: usize, max_len: usize) -> Option<Vec<SPat>> {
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
