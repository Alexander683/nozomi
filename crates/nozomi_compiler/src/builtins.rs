//! What the interpreter provides in Rust: operators, formatting, and a
//! small set of stand-ins for the standard library.
//!
//! The standard library is the owner's to write (AGENTS.md rule 12). The
//! methods here exist only so programs can run before it does; each will
//! be replaced by the owner's Nozomi code. `STAND_INS` lists them all.

use crate::ast::BinOp;
use crate::eval::{err, Interp, R};
use crate::value::*;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

pub type Span = std::ops::Range<usize>;

/// Every stand-in, for the owner's std planning (`nozomi stand-ins`).
pub const STAND_INS: &[&str] = &[
    "print x", "eprint x", "log x", "drop x",
    "String: len is_empty lower upper trim lines words chars bytes parse clone share push_str push contains starts_with ends_with split replace repeat find",
    "Vector: len is_empty pop first last clone share sum count max min reverse sort enumerate push get contains insert remove map filter fold any all find join zip sort_by extend take skip",
    "Map: len is_empty keys values clone get insert remove contains_key",
    "integers: abs pow min max; floats: sqrt abs floor ceil round ieee_eq min max total_cmp; char: is_digit is_alphabetic is_whitespace is_uppercase is_lowercase to_digit lower upper",
    "Option: is_some is_none unwrap expect unwrap_or unwrap_or_else map; Result: is_ok is_err unwrap expect unwrap_or map map_err",
    "Vector.new Vector.from Vector.filled Map.new String.new String.from, <int>.from <int>.try_from f64.from, <int>.MAX <int>.MIN f64.PI",
    "Fs.read Fs.write Io.read_line",
    "Atomic.new; Atomic: load store swap fetch_add fetch_sub",
];

pub fn is_prelude_fn(n: &str) -> bool {
    matches!(n, "print" | "eprint" | "log" | "drop")
}

pub fn is_builtin_type(n: &str) -> bool {
    matches!(
        n,
        "Vector"
            | "Map"
            | "String"
            | "List"
            | "Atomic"
            | "Ptr"
            | "Intrinsics"
            | "Fs"
            | "Io"
            | "Option"
            | "Result"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "usize"
            | "isize"
            | "f32"
            | "f64"
            | "char"
            | "bool"
    )
}

fn int_bounds(t: &str) -> Option<(i128, i128)> {
    Some(match t {
        "i8" => (i8::MIN as i128, i8::MAX as i128),
        "i16" => (i16::MIN as i128, i16::MAX as i128),
        "i32" => (i32::MIN as i128, i32::MAX as i128),
        "i64" | "isize" => (i64::MIN as i128, i64::MAX as i128),
        "u8" => (0, u8::MAX as i128),
        "u16" => (0, u16::MAX as i128),
        "u32" => (0, u32::MAX as i128),
        "u64" | "usize" => (0, i64::MAX as i128),
        _ => return None,
    })
}

// ------------------------------------------------------------- formatting

pub fn fmt_float(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

pub fn display(v: &Value) -> String {
    match v {
        Value::Str(s) => s.borrow().clone(),
        Value::Char(c) => c.to_string(),
        _ => debug(v),
    }
}

pub fn debug(v: &Value) -> String {
    match v {
        Value::Unit => "()".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(f) => fmt_float(*f),
        Value::Char(c) => format!("{c:?}"),
        Value::Str(s) => format!("{:?}", s.borrow()),
        Value::Tuple(t) => format!("({})", t.iter().map(debug).collect::<Vec<_>>().join(", ")),
        Value::List(l) => format!("[{}]", l.borrow().iter().map(debug).collect::<Vec<_>>().join(", ")),
        Value::Map(m) => format!(
            "{{{}}}",
            m.borrow()
                .entries
                .iter()
                .map(|(k, v)| format!("{}: {}", debug(k), debug(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Range(a, b) => format!("{a}..{b}"),
        Value::Atomic(a) => format!("Atomic {}", debug(&a.borrow())),
        Value::Ptr(..) => "*mut".into(),
        Value::Struct(o) => {
            let TypeKind::Struct { fields } = &o.ty.kind else { return o.ty.name.clone() };
            let vals = o.fields.borrow();
            let inner: Vec<String> =
                fields.iter().zip(vals.iter()).map(|(n, v)| format!("{n}: {}", debug(v))).collect();
            format!("{} {{ {} }}", crate::link::short_name(&o.ty.name), inner.join(", "))
        }
        Value::Variant(var) => {
            let vals = var.fields.borrow();
            if let Some(names) = &var.field_names {
                let inner: Vec<String> =
                    names.iter().zip(vals.iter()).map(|(n, v)| format!("{n}: {}", debug(v))).collect();
                return format!("{} {{ {} }}", var.name, inner.join(", "));
            }
            let mut s = var.name.clone();
            for f in vals.iter() {
                let d = debug(f);
                let needs_parens = matches!(f, Value::Variant(v) if !v.fields.borrow().is_empty() && v.field_names.is_none())
                    || matches!(f, Value::Int(n) if *n < 0)
                    || matches!(f, Value::Float(x) if *x < 0.0);
                s.push(' ');
                if needs_parens {
                    s.push_str(&format!("({d})"));
                } else {
                    s.push_str(&d);
                }
            }
            s
        }
        Value::Func(_) => "<function>".into(),
        Value::Type(t) => format!("<type {}>", t.name),
    }
}

/// `#{value:spec}` (D315): `[[fill]align][width][.precision][?]`.
pub fn format_spec<'a>(v: &Value<'a>, spec: Option<&str>, span: &Span) -> R<'a, String> {
    let Some(spec) = spec else { return Ok(display(v)) };
    let mut chars: Vec<char> = spec.chars().collect();
    let mut is_debug = false;
    let mut hex = false;
    if chars.last() == Some(&'?') {
        is_debug = true;
        chars.pop();
    } else if chars.last() == Some(&'x') {
        hex = true;
        chars.pop();
    }
    let mut i = 0;
    let mut align = None;
    let mut fill = ' ';
    if chars.len() >= 2 && matches!(chars[1], '<' | '>' | '^') {
        fill = chars[0];
        align = Some(chars[1]);
        i = 2;
    } else if !chars.is_empty() && matches!(chars[0], '<' | '>' | '^') {
        align = Some(chars[0]);
        i = 1;
    }
    if align.is_none() && chars.get(i) == Some(&'0') && chars.len() > i + 1 {
        fill = '0';
        align = Some('>');
        i += 1;
    }
    let mut width = String::new();
    while i < chars.len() && chars[i].is_ascii_digit() {
        width.push(chars[i]);
        i += 1;
    }
    let mut prec = None;
    if i < chars.len() && chars[i] == '.' {
        i += 1;
        let mut p = String::new();
        while i < chars.len() && chars[i].is_ascii_digit() {
            p.push(chars[i]);
            i += 1;
        }
        prec = p.parse::<usize>().ok();
    }
    if i != chars.len() {
        return err(span, format!("`{spec}` is not a format spec"));
    }
    let body = if is_debug {
        debug(v)
    } else if hex {
        match v {
            Value::Int(n) => format!("{n:x}"),
            other => return err(span, format!("`x` needs an integer, found {}", other.type_name())),
        }
    } else {
        match (v, prec) {
            (Value::Float(f), Some(p)) => format!("{f:.p$}"),
            (_, Some(_)) => return err(span, format!("a precision needs a float, found {}", v.type_name())),
            _ => display(v),
        }
    };
    let width: usize = width.parse().unwrap_or(0);
    let len = body.chars().count();
    if len >= width {
        return Ok(body);
    }
    let pad = width - len;
    let numeric = matches!(v, Value::Int(_) | Value::Float(_));
    let align = align.unwrap_or(if numeric { '>' } else { '<' });
    let fill_s = |n: usize| std::iter::repeat_n(fill, n).collect::<String>();
    Ok(match align {
        '<' => format!("{body}{}", fill_s(pad)),
        '>' => format!("{}{body}", fill_s(pad)),
        _ => format!("{}{body}{}", fill_s(pad / 2), fill_s(pad - pad / 2)),
    })
}

// ------------------------------------------------------------- operators

pub fn index_of<'a>(i: &Value<'a>, len: usize, span: &Span) -> R<'a, usize> {
    match i {
        Value::Int(n) if *n >= 0 && (*n as usize) < len => Ok(*n as usize),
        Value::Int(n) => err(span, format!("index {n} is out of bounds for length {len}")),
        other => err(span, format!("an index must be an integer, found {}", other.type_name())),
    }
}

/// The default a missing map entry starts from under `m[k] op= v`.
pub fn zero_like<'a>(v: &Value<'a>) -> Value<'a> {
    match v {
        Value::Float(_) => Value::Float(0.0),
        Value::Str(_) => Value::str(""),
        Value::List(_) => Value::list(vec![]),
        _ => Value::Int(0),
    }
}

pub fn values_eq<'a>(a: &Value<'a>, b: &Value<'a>, span: &Span) -> R<'a, bool> {
    Ok(match (a, b) {
        (Value::Unit, Value::Unit) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => *x.borrow() == *y.borrow(),
        (Value::Float(_), Value::Float(_)) => {
            return err(span, "floats have no `==`: use `.ieee_eq` or compare with a tolerance (D92)")
        }
        (Value::Tuple(x), Value::Tuple(y)) => {
            if x.len() != y.len() {
                return Ok(false);
            }
            for (p, q) in x.iter().zip(y.iter()) {
                if !values_eq(p, q, span)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::List(x), Value::List(y)) => {
            let (x, y) = (x.borrow(), y.borrow());
            if x.len() != y.len() {
                return Ok(false);
            }
            for (p, q) in x.iter().zip(y.iter()) {
                if !values_eq(p, q, span)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Variant(x), Value::Variant(y)) => {
            if x.name != y.name {
                return Ok(false);
            }
            let (fx, fy) = (x.fields.borrow(), y.fields.borrow());
            for (p, q) in fx.iter().zip(fy.iter()) {
                if !values_eq(p, q, span)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Struct(x), Value::Struct(y)) => {
            if !Rc::ptr_eq(&x.ty, &y.ty) {
                return err(span, format!("`==` needs the same type on both sides: {} and {}", x.ty.name, y.ty.name));
            }
            let (fx, fy) = (x.fields.borrow(), y.fields.borrow());
            for (p, q) in fx.iter().zip(fy.iter()) {
                if !values_eq(p, q, span)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Range(a, b), Value::Range(c, d)) => a == c && b == d,
        (x, y) if x.type_name() != y.type_name() => {
            return err(
                span,
                format!("`==` needs the same type on both sides: {} and {}", x.type_name(), y.type_name()),
            )
        }
        (x, _) => return err(span, format!("a {} can't be compared with `==`", x.type_name())),
    })
}

pub fn compare<'a>(a: &Value<'a>, b: &Value<'a>, span: &Span) -> R<'a, Ordering> {
    Ok(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => match x.partial_cmp(y) {
            Some(o) => o,
            None => return err(span, "a NaN can't be ordered: use `total_cmp`"),
        },
        (Value::Char(x), Value::Char(y)) => x.cmp(y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Str(x), Value::Str(y)) => x.borrow().as_str().cmp(y.borrow().as_str()),
        (Value::Tuple(x), Value::Tuple(y)) => {
            for (p, q) in x.iter().zip(y.iter()) {
                let o = compare(p, q, span)?;
                if o != Ordering::Equal {
                    return Ok(o);
                }
            }
            x.len().cmp(&y.len())
        }
        (Value::List(x), Value::List(y)) => {
            let (x, y) = (x.borrow(), y.borrow());
            for (p, q) in x.iter().zip(y.iter()) {
                let o = compare(p, q, span)?;
                if o != Ordering::Equal {
                    return Ok(o);
                }
            }
            x.len().cmp(&y.len())
        }
        (x, y) => return err(span, format!("can't order a {} and a {}", x.type_name(), y.type_name())),
    })
}

pub fn binop<'a>(it: &mut Interp<'a>, op: BinOp, a: Value<'a>, b: Value<'a>, span: &Span) -> R<'a, Value<'a>> {
    use BinOp::*;
    match op {
        Eq => return Ok(Value::Bool(values_eq(&a, &b, span)?)),
        Ne => return Ok(Value::Bool(!values_eq(&a, &b, span)?)),
        Lt | Le | Gt | Ge => {
            let o = compare(&a, &b, span)?;
            return Ok(Value::Bool(match op {
                Lt => o == Ordering::Less,
                Le => o != Ordering::Greater,
                Gt => o == Ordering::Greater,
                _ => o != Ordering::Less,
            }));
        }
        Pipe => return it.apply(&b, vec![(None, a)], span),
        _ => {}
    }
    if op == Shr || op == Compose {
        if let (Value::Func(_), Value::Func(_)) = (&a, &b) {
            return Ok(Value::Func(Rc::new(Func::Compose(a, b))));
        }
    }
    match (&a, &b) {
        (Value::Int(x), Value::Int(y)) => {
            let (x, y) = (*x, *y);
            let r = match op {
                Add => x.checked_add(y),
                Sub => x.checked_sub(y),
                Mul => x.checked_mul(y),
                Div => {
                    if y == 0 {
                        return err(span, "division by zero");
                    }
                    x.checked_div(y)
                }
                Rem => {
                    if y == 0 {
                        return err(span, "remainder by zero");
                    }
                    x.checked_rem(y)
                }
                WrapAdd => Some(x.wrapping_add(y)),
                WrapSub => Some(x.wrapping_sub(y)),
                WrapMul => Some(x.wrapping_mul(y)),
                Shl => u32::try_from(y).ok().and_then(|s| x.checked_shl(s)),
                Shr | Compose => u32::try_from(y).ok().and_then(|s| x.checked_shr(s)),
                Xor => Some(x ^ y),
                And => Some(x & y),
                Or => Some(x | y),
                _ => unreachable!(),
            };
            // The checker's type for this operation, if it found one.
            let r = match (r, it.int_ops.get(span)) {
                (Some(n), Some(t)) => {
                    let (lo, hi) = crate::check::int_range(t);
                    let n128 = n as i128;
                    if matches!(op, WrapAdd | WrapSub | WrapMul) {
                        let width = hi - lo + 1;
                        Some(((n128 - lo).rem_euclid(width) + lo) as i64)
                    } else if n128 < lo || n128 > hi {
                        None
                    } else {
                        Some(n)
                    }
                }
                (r, _) => r,
            };
            match r {
                Some(n) => Ok(Value::Int(n)),
                None => {
                    let t = it.int_ops.get(span).map(|t| format!(" on `{t}`")).unwrap_or_default();
                    err(
                        span,
                        format!("integer overflow in `{}`{t} (it traps, always; `{}%` wraps)", op.text(), op.text()),
                    )
                }
            }
        }
        (Value::Float(x), Value::Float(y)) => {
            let (x, y) = (*x, *y);
            Ok(Value::Float(match op {
                Add => x + y,
                Sub => x - y,
                Mul => x * y,
                Div => x / y,
                Rem => x % y,
                _ => return err(span, format!("`{}` doesn't apply to floats", op.text())),
            }))
        }
        (Value::Bool(x), Value::Bool(y)) if op == Xor => Ok(Value::Bool(x ^ y)),
        (Value::Str(_), Value::Str(_)) if op == Add => err(span, "String has no `+`: write \"#{a}#{b}\""),
        (Value::Int(_), Value::Float(_)) | (Value::Float(_), Value::Int(_)) => err(
            span,
            format!("`{}` needs the same type on both sides: integer and float (convert with `f64.from`)", op.text()),
        ),
        (x, y) => err(span, format!("`{}` doesn't apply to a {} and a {}", op.text(), x.type_name(), y.type_name())),
    }
}

// ------------------------------------------------------------- methods

const ZERO_ARG: &[&str] = &[
    "str.len",
    "str.is_empty",
    "str.lower",
    "str.upper",
    "str.trim",
    "str.lines",
    "str.words",
    "str.chars",
    "str.bytes",
    "str.parse",
    "str.clone",
    "str.share",
    "list.len",
    "list.is_empty",
    "list.pop",
    "list.first",
    "list.last",
    "list.clone",
    "list.share",
    "list.sum",
    "list.count",
    "list.max",
    "list.min",
    "list.reverse",
    "list.sort",
    "list.enumerate",
    "list.collect",
    "list.iter",
    "map.len",
    "map.is_empty",
    "map.keys",
    "map.values",
    "map.clone",
    "map.share",
    "int.abs",
    "float.sqrt",
    "float.abs",
    "float.floor",
    "float.ceil",
    "float.round",
    "char.is_digit",
    "char.is_alphabetic",
    "char.is_whitespace",
    "char.is_uppercase",
    "char.is_lowercase",
    "char.to_digit",
    "char.lower",
    "char.upper",
    "opt.is_some",
    "opt.is_none",
    "opt.unwrap",
    "res.is_ok",
    "res.is_err",
    "res.unwrap",
    "range.len",
    "range.sum",
    "range.enumerate",
    "range.count",
    "any.clone",
    "any.share",
    "ptr.read",
    "ptr.is_null",
    "ptr.as_const",
];

fn kind_prefix(v: &Value) -> &'static str {
    match v {
        Value::Str(_) => "str",
        Value::List(_) => "list",
        Value::Map(_) => "map",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Char(_) => "char",
        Value::Range(..) => "range",
        Value::Atomic(_) => "atomic",
        Value::Ptr(..) => "ptr",
        Value::Variant(var) if matches!(var.name.as_str(), "Some" | "None") && var.ty.is_none() => "opt",
        Value::Variant(var) if matches!(var.name.as_str(), "Ok" | "Err") && var.ty.is_none() => "res",
        _ => "any",
    }
}

fn pointer<'a>(v: &Value<'a>, span: &Span) -> R<'a, (Slots<'a>, usize)> {
    match v {
        Value::Ptr(Some(slots), at) => Ok((slots.clone(), *at)),
        Value::Ptr(None, _) => err(span, "this pointer is null"),
        other => err(span, format!("expected a raw pointer, found a {}", other.type_name())),
    }
}
const OUTSIDE: &str = "this pointer is outside its memory, or the memory was freed";
pub fn read_slot<'a>(p: &Value<'a>, span: &Span) -> R<'a, Value<'a>> {
    let (slots, at) = pointer(p, span)?;
    let slot = slots.borrow().get(at).cloned();
    match slot {
        Some(Some(v)) => Ok(v),
        Some(None) => err(span, "nothing was written here yet"),
        None => err(span, OUTSIDE),
    }
}
pub fn write_slot<'a>(p: &Value<'a>, v: Value<'a>, span: &Span) -> R<'a, ()> {
    let (slots, at) = pointer(p, span)?;
    match slots.borrow_mut().get_mut(at) {
        Some(slot) => *slot = Some(v),
        None => return err(span, OUTSIDE),
    }
    Ok(())
}

/// `v.name` for a built-in value.
pub fn method<'a>(it: &mut Interp<'a>, v: &Value<'a>, name: &str, span: &Span) -> R<'a, Value<'a>> {
    let mut full = format!("{}.{name}", kind_prefix(v));
    if matches!(name, "clone" | "share") && !matches!(kind_prefix(v), "str" | "list" | "map") {
        full = format!("any.{name}");
    }
    let known = ZERO_ARG.contains(&full.as_str()) || WITH_ARGS.contains(&full.as_str());
    if !known {
        return err(span, format!("a {} has no field or method `{name}`", v.type_name()));
    }
    if ZERO_ARG.contains(&full.as_str()) {
        return call(it, &full, Some(v.clone()), vec![], span);
    }
    Ok(Value::Func(Rc::new(Func::Builtin { name: full, recv: Some(v.clone()) })))
}

const WITH_ARGS: &[&str] = &[
    "str.push_str",
    "str.push",
    "str.contains",
    "str.starts_with",
    "str.ends_with",
    "str.split",
    "str.replace",
    "str.repeat",
    "str.find",
    "list.push",
    "list.get",
    "list.contains",
    "list.insert",
    "list.remove",
    "list.map",
    "list.filter",
    "list.fold",
    "list.any",
    "list.all",
    "list.find",
    "list.join",
    "list.zip",
    "list.sort_by",
    "list.extend",
    "list.take",
    "list.skip",
    "map.get",
    "map.insert",
    "map.remove",
    "map.contains_key",
    "int.pow",
    "int.min",
    "int.max",
    "float.ieee_eq",
    "float.min",
    "float.max",
    "float.total_cmp",
    "opt.expect",
    "opt.unwrap_or",
    "opt.unwrap_or_else",
    "opt.map",
    "res.expect",
    "res.unwrap_or",
    "res.map",
    "res.map_err",
    "range.map",
    "range.filter",
    "range.fold",
    "atomic.load",
    "atomic.store",
    "atomic.swap",
    "atomic.fetch_add",
    "atomic.fetch_sub",
    "ptr.write",
    "ptr.add",
    "ptr.copy_from",
];

/// 32 bits nobody can predict, for seeding `Random`.
fn entropy() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() as u32
}

/// `Type.name` for a built-in type.
pub fn associated<'a>(it: &mut Interp<'a>, ty: &str, name: &str, span: &Span) -> R<'a, Value<'a>> {
    if let Some((lo, hi)) = int_bounds(ty) {
        match name {
            "MAX" => return Ok(Value::Int(hi.min(i64::MAX as i128) as i64)),
            "MIN" => return Ok(Value::Int(lo as i64)),
            _ => {}
        }
    }
    if matches!(ty, "f32" | "f64") && name == "PI" {
        return Ok(Value::Float(std::f64::consts::PI));
    }
    let full = match (ty, name) {
        ("Vector" | "List", "new") => return Ok(Value::list(vec![])),
        ("Map", "new") => return Ok(Value::Map(Rc::new(RefCell::new(MapData::default())))),
        ("String", "new") => return Ok(Value::str("")),
        ("Ptr", "null" | "null_mut") => return Ok(Value::Ptr(None, 0)),
        ("Ptr", "from_mut" | "from_ref") => format!("Ptr.{name}"),
        ("Intrinsics", "alloc" | "free" | "replace" | "hash" | "debug_check") => format!("Intrinsics.{name}"),
        ("Intrinsics", "entropy") => return Ok(Value::Int(entropy() as i64)),
        ("Io", "read_line") => return call(it, "Io.read_line", None, vec![], span),
        ("Vector" | "List", "from" | "filled" | "with_capacity") => format!("Vector.{name}"),
        ("String", "from") => "String.from".to_string(),
        ("Atomic", "new") => "Atomic.new".to_string(),
        ("Fs", "read" | "write") => format!("Fs.{name}"),
        (t, "from" | "try_from") if int_bounds(t).is_some() || matches!(t, "f32" | "f64" | "char") => {
            format!("{t}.{name}")
        }
        ("String", m)
            if ZERO_ARG.contains(&format!("str.{m}").as_str()) || WITH_ARGS.contains(&format!("str.{m}").as_str()) =>
        {
            format!("str.{m}")
        }
        ("Vector", m)
            if ZERO_ARG.contains(&format!("list.{m}").as_str())
                || WITH_ARGS.contains(&format!("list.{m}").as_str()) =>
        {
            format!("list.{m}")
        }
        ("f32" | "f64", m)
            if WITH_ARGS.contains(&format!("float.{m}").as_str())
                || ZERO_ARG.contains(&format!("float.{m}").as_str()) =>
        {
            format!("float.{m}")
        }
        _ => {
            return err(
                span,
                format!(
                "`{ty}.{name}` isn't available in the interpreter yet (the standard library is still to be written)"
            ),
            )
        }
    };
    Ok(Value::Func(Rc::new(Func::Builtin { name: full, recv: None })))
}

fn arg<'a>(args: &[(Option<String>, Value<'a>)], i: usize, name: &str, span: &Span) -> R<'a, Value<'a>> {
    match args.get(i) {
        Some((_, v)) => Ok(v.clone()),
        None => err(span, format!("`{name}` needs more arguments")),
    }
}

fn as_str<'a>(v: &Value<'a>, span: &Span) -> R<'a, String> {
    match v {
        Value::Str(s) => Ok(s.borrow().clone()),
        other => err(span, format!("expected a String, found {}", other.type_name())),
    }
}

fn as_int<'a>(v: &Value<'a>, span: &Span) -> R<'a, i64> {
    match v {
        Value::Int(n) => Ok(*n),
        other => err(span, format!("expected an integer, found {}", other.type_name())),
    }
}

fn items_of<'a>(v: &Value<'a>, span: &Span) -> R<'a, Vec<Value<'a>>> {
    match v {
        Value::List(l) => Ok(l.borrow().clone()),
        Value::Range(a, b) => Ok((*a..*b).map(Value::Int).collect()),
        Value::Str(s) => Ok(s.borrow().chars().map(Value::Char).collect()),
        other => err(span, format!("expected a Vector, found {}", other.type_name())),
    }
}

/// Call the built-in `name`. A method gets its receiver in `recv`; called
/// as a function value (`String.trim`), the receiver is the first argument.
pub fn call<'a>(
    it: &mut Interp<'a>,
    name: &str,
    recv: Option<Value<'a>>,
    mut args: Vec<(Option<String>, Value<'a>)>,
    span: &Span,
) -> R<'a, Value<'a>> {
    let needs_recv = ["str.", "list.", "map.", "atomic.", "ptr.", "int.", "float.", "opt.", "res.", "range.", "any."]
        .iter()
        .any(|p| name.starts_with(p))
        || (name.starts_with("char.") && !name.ends_with("from"));
    let recv = match recv {
        Some(r) => Some(r),
        None if needs_recv => {
            if args.is_empty() {
                return err(span, format!("`{name}` needs a value to work on"));
            }
            Some(args.remove(0).1)
        }
        None => None,
    };
    let r = recv.clone().unwrap_or(Value::Unit);
    let a = |i: usize| arg(&args, i, name, span);
    match name {
        // ---- prelude
        "print" => {
            let v = a(0)?;
            let s = format!("{}\n", display(&v));
            it.write_out(&s);
            Ok(Value::Unit)
        }
        "eprint" => {
            let v = a(0)?;
            let s = format!("{}\n", display(&v));
            it.write_err(&s);
            Ok(Value::Unit)
        }
        "log" => {
            let v = a(0)?;
            let s = format!("[log] {}\n", display(&v));
            it.write_err(&s);
            Ok(Value::Unit)
        }
        "drop" => Ok(Value::Unit),

        // ---- any
        "any.clone" | "str.clone" | "list.clone" | "map.clone" => Ok(r.deep_clone()),
        "any.share" | "str.share" | "list.share" | "map.share" => Ok(r),

        // ---- strings
        "str.len" => Ok(Value::Int(as_str(&r, span)?.len() as i64)),
        "str.is_empty" => Ok(Value::Bool(as_str(&r, span)?.is_empty())),
        "str.lower" => Ok(Value::str(as_str(&r, span)?.to_lowercase())),
        "str.upper" => Ok(Value::str(as_str(&r, span)?.to_uppercase())),
        "str.trim" => Ok(Value::str(as_str(&r, span)?.trim())),
        "str.lines" => Ok(Value::list(as_str(&r, span)?.lines().map(Value::str).collect())),
        "str.words" => Ok(Value::list(as_str(&r, span)?.split_whitespace().map(Value::str).collect())),
        "str.chars" => Ok(Value::list(as_str(&r, span)?.chars().map(Value::Char).collect())),
        "str.bytes" => Ok(Value::list(as_str(&r, span)?.bytes().map(|b| Value::Int(b as i64)).collect())),
        "str.parse" => {
            let s = as_str(&r, span)?;
            let t = s.trim();
            Ok(if let Ok(n) = t.parse::<i64>() {
                Value::ok(Value::Int(n))
            } else if let Ok(f) = t.parse::<f64>() {
                Value::ok(Value::Float(f))
            } else {
                Value::err(Value::str(format!("`{s}` is not a number")))
            })
        }
        "str.push_str" => {
            let s = as_str(&a(0)?, span)?;
            if let Value::Str(rs) = &r {
                rs.borrow_mut().push_str(&s);
            }
            Ok(Value::Unit)
        }
        "str.push" => {
            let Value::Char(c) = a(0)? else { return err(span, "`push` on a String takes a char") };
            if let Value::Str(rs) = &r {
                rs.borrow_mut().push(c);
            }
            Ok(Value::Unit)
        }
        "str.contains" => Ok(Value::Bool(as_str(&r, span)?.contains(as_str(&a(0)?, span)?.as_str()))),
        "str.starts_with" => Ok(Value::Bool(as_str(&r, span)?.starts_with(as_str(&a(0)?, span)?.as_str()))),
        "str.ends_with" => Ok(Value::Bool(as_str(&r, span)?.ends_with(as_str(&a(0)?, span)?.as_str()))),
        "str.split" => {
            let s = as_str(&r, span)?;
            let sep = as_str(&a(0)?, span)?;
            Ok(Value::list(s.split(sep.as_str()).map(Value::str).collect()))
        }
        "str.replace" => {
            Ok(Value::str(as_str(&r, span)?.replace(as_str(&a(0)?, span)?.as_str(), as_str(&a(1)?, span)?.as_str())))
        }
        "str.repeat" => Ok(Value::str(as_str(&r, span)?.repeat(as_int(&a(0)?, span)?.max(0) as usize))),
        "str.find" => {
            Ok(Value::option(as_str(&r, span)?.find(as_str(&a(0)?, span)?.as_str()).map(|i| Value::Int(i as i64))))
        }
        "String.from" => {
            let v = a(0)?;
            Ok(Value::str(display(&v)))
        }

        // ---- vectors
        "Vector.from" => Ok(Value::list(items_of(&a(0)?, span)?)),
        "Vector.filled" => {
            let n = as_int(&a(0)?, span)?;
            let x = a(1)?;
            Ok(Value::list((0..n.max(0)).map(|_| x.deep_clone()).collect()))
        }
        "Atomic.new" => Ok(Value::Atomic(Rc::new(RefCell::new(a(0)?)))),
        "atomic.load" | "atomic.store" | "atomic.swap" | "atomic.fetch_add" | "atomic.fetch_sub" => {
            let Value::Atomic(cell) = &r else { return err(span, "expected an Atomic") };
            let old = cell.borrow().clone();
            let new = match name {
                "atomic.load" => return Ok(old),
                "atomic.fetch_add" => binop(it, BinOp::Add, old.clone(), a(0)?, span)?,
                "atomic.fetch_sub" => binop(it, BinOp::Sub, old.clone(), a(0)?, span)?,
                _ => a(0)?,
            };
            *cell.borrow_mut() = new;
            Ok(if name == "atomic.store" { Value::Unit } else { old })
        }
        "Intrinsics.alloc" => {
            Ok(Value::Ptr(Some(Rc::new(RefCell::new(vec![None; as_int(&a(0)?, span)?.max(0) as usize]))), 0))
        }
        "Intrinsics.debug_check" => match a(0)? {
            Value::Bool(true) => Ok(Value::Unit),
            _ => err(span, "an unsafe operation was used outside its rules"),
        },
        "Intrinsics.free" => {
            let (slots, _) = pointer(&a(0)?, span)?;
            slots.borrow_mut().clear();
            Ok(Value::Unit)
        }
        "Ptr.from_mut" | "Ptr.from_ref" | "Intrinsics.replace" | "Intrinsics.hash" => {
            err(span, format!("`nozomi run` doesn't have `{name}` yet; `nozomi build` does"))
        }
        "ptr.is_null" => Ok(Value::Bool(matches!(r, Value::Ptr(None, _)))),
        "ptr.as_const" => Ok(r),
        "ptr.add" => {
            let (slots, at) = pointer(&r, span)?;
            Ok(Value::Ptr(Some(slots), at + as_int(&a(0)?, span)? as usize))
        }
        "ptr.read" => read_slot(&r, span),
        "ptr.write" => {
            write_slot(&r, a(0)?, span)?;
            Ok(Value::Unit)
        }
        "ptr.copy_from" => {
            let ((to, at), (from, start)) = (pointer(&r, span)?, pointer(&a(0)?, span)?);
            let count = as_int(&a(1)?, span)? as usize;
            let moved: Vec<_> = from.borrow().iter().skip(start).take(count).cloned().collect();
            if moved.len() < count || at + count > to.borrow().len() {
                return err(span, "this copies memory outside what was allocated");
            }
            to.borrow_mut()[at..at + count].clone_from_slice(&moved);
            Ok(Value::Unit)
        }
        "Vector.with_capacity" => Ok(Value::list(vec![])),
        "list.collect" | "list.iter" => Ok(r),
        "list.len" | "list.count" => Ok(Value::Int(items_of(&r, span)?.len() as i64)),
        "range.len" | "range.count" => Ok(Value::Int(items_of(&r, span)?.len() as i64)),
        "list.is_empty" => Ok(Value::Bool(items_of(&r, span)?.is_empty())),
        "list.push" => {
            let Value::List(l) = &r else { unreachable!() };
            l.borrow_mut().push(a(0)?.copied());
            Ok(Value::Unit)
        }
        "list.pop" => {
            let Value::List(l) = &r else { unreachable!() };
            let v = l.borrow_mut().pop();
            Ok(Value::option(v))
        }
        "list.first" => Ok(Value::option(items_of(&r, span)?.first().cloned())),
        "list.last" => Ok(Value::option(items_of(&r, span)?.last().cloned())),
        "list.get" => {
            let items = items_of(&r, span)?;
            let i = as_int(&a(0)?, span)?;
            Ok(Value::option(if i >= 0 { items.get(i as usize).cloned() } else { None }))
        }
        "list.contains" => {
            let x = a(0)?;
            for item in items_of(&r, span)? {
                if values_eq(&item, &x, span)? {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }
        "list.insert" => {
            let Value::List(l) = &r else { unreachable!() };
            let i = as_int(&a(0)?, span)?;
            let len = l.borrow().len();
            if i < 0 || i as usize > len {
                return err(span, format!("insert index {i} is out of bounds for length {len}"));
            }
            l.borrow_mut().insert(i as usize, a(1)?);
            Ok(Value::Unit)
        }
        "list.remove" => {
            let Value::List(l) = &r else { unreachable!() };
            let len = l.borrow().len();
            let i = index_of(&a(0)?, len, span)?;
            Ok(l.borrow_mut().remove(i))
        }
        "list.reverse" => {
            let Value::List(l) = &r else { unreachable!() };
            l.borrow_mut().reverse();
            Ok(Value::Unit)
        }
        "list.sort" => {
            let Value::List(l) = &r else { unreachable!() };
            let mut items = l.borrow().clone();
            let mut failure = None;
            items.sort_by(|x, y| {
                compare(x, y, span).unwrap_or_else(|e| {
                    failure.get_or_insert(e);
                    Ordering::Equal
                })
            });
            if let Some(e) = failure {
                return Err(e);
            }
            *l.borrow_mut() = items;
            Ok(Value::Unit)
        }
        "list.sort_by" => {
            let Value::List(l) = &r else { unreachable!() };
            let f = a(0)?;
            let items = l.borrow().clone();
            let mut keyed = Vec::with_capacity(items.len());
            for item in items {
                let k = it.apply(&f, vec![(None, item.clone())], span)?;
                keyed.push((k, item));
            }
            let mut failure = None;
            keyed.sort_by(|x, y| {
                compare(&x.0, &y.0, span).unwrap_or_else(|e| {
                    failure.get_or_insert(e);
                    Ordering::Equal
                })
            });
            if let Some(e) = failure {
                return Err(e);
            }
            *l.borrow_mut() = keyed.into_iter().map(|p| p.1).collect();
            Ok(Value::Unit)
        }
        "list.enumerate" | "range.enumerate" => Ok(Value::list(
            items_of(&r, span)?
                .into_iter()
                .enumerate()
                .map(|(i, v)| Value::tuple(vec![Value::Int(i as i64), v]))
                .collect(),
        )),
        "list.sum" | "range.sum" => {
            let items = items_of(&r, span)?;
            let mut acc = match items.first() {
                Some(Value::Float(_)) => Value::Float(0.0),
                _ => Value::Int(0),
            };
            for x in items {
                acc = binop(it, BinOp::Add, acc, x, span)?;
            }
            Ok(acc)
        }
        "list.max" | "list.min" => {
            let items = items_of(&r, span)?;
            let mut best: Option<Value> = None;
            for x in items {
                best = Some(match best {
                    None => x,
                    Some(b) => {
                        let o = compare(&x, &b, span)?;
                        if (name == "list.max" && o == Ordering::Greater) || (name == "list.min" && o == Ordering::Less)
                        {
                            x
                        } else {
                            b
                        }
                    }
                });
            }
            Ok(Value::option(best))
        }
        "list.map" | "range.map" => {
            let f = a(0)?;
            let mut out = Vec::new();
            for x in items_of(&r, span)? {
                out.push(it.apply(&f, vec![(None, x)], span)?);
            }
            Ok(Value::list(out))
        }
        "list.filter" | "range.filter" => {
            let f = a(0)?;
            let mut out = Vec::new();
            for x in items_of(&r, span)? {
                if let Value::Bool(true) = it.apply(&f, vec![(None, x.clone())], span)? {
                    out.push(x);
                }
            }
            Ok(Value::list(out))
        }
        "list.fold" | "range.fold" => {
            let mut acc = a(0)?;
            let f = a(1)?;
            for x in items_of(&r, span)? {
                acc = it.apply(&f, vec![(None, acc), (None, x)], span)?;
            }
            Ok(acc)
        }
        "list.any" | "list.all" => {
            let f = a(0)?;
            let want_any = name == "list.any";
            for x in items_of(&r, span)? {
                let Value::Bool(b) = it.apply(&f, vec![(None, x)], span)? else {
                    return err(span, "the function must return a bool");
                };
                if b == want_any {
                    return Ok(Value::Bool(want_any));
                }
            }
            Ok(Value::Bool(!want_any))
        }
        "list.find" => {
            let f = a(0)?;
            for x in items_of(&r, span)? {
                if let Value::Bool(true) = it.apply(&f, vec![(None, x.clone())], span)? {
                    return Ok(Value::some(x));
                }
            }
            Ok(Value::none())
        }
        "list.join" => {
            let sep = as_str(&a(0)?, span)?;
            Ok(Value::str(items_of(&r, span)?.iter().map(display).collect::<Vec<_>>().join(&sep)))
        }
        "list.zip" => {
            let other = items_of(&a(0)?, span)?;
            Ok(Value::list(items_of(&r, span)?.into_iter().zip(other).map(|(x, y)| Value::tuple(vec![x, y])).collect()))
        }
        "list.extend" => {
            let Value::List(l) = &r else { unreachable!() };
            let more = items_of(&a(0)?, span)?;
            l.borrow_mut().extend(more);
            Ok(Value::Unit)
        }
        "list.take" => {
            let n = as_int(&a(0)?, span)?.max(0) as usize;
            Ok(Value::list(items_of(&r, span)?.into_iter().take(n).collect()))
        }
        "list.skip" => {
            let n = as_int(&a(0)?, span)?.max(0) as usize;
            Ok(Value::list(items_of(&r, span)?.into_iter().skip(n).collect()))
        }

        // ---- maps
        "map.len" | "map.is_empty" | "map.keys" | "map.values" | "map.get" | "map.insert" | "map.remove"
        | "map.contains_key" => {
            let Value::Map(m) = &r else { unreachable!() };
            let key = |v: &Value<'a>| {
                v.key().ok_or(()).or_else(|_| err(span, format!("a {} can't be a map key", v.type_name())))
            };
            match name {
                "map.len" => Ok(Value::Int(m.borrow().entries.len() as i64)),
                "map.is_empty" => Ok(Value::Bool(m.borrow().entries.is_empty())),
                "map.keys" => Ok(Value::list(m.borrow().entries.iter().map(|e| e.0.clone()).collect())),
                "map.values" => Ok(Value::list(m.borrow().entries.iter().map(|e| e.1.clone()).collect())),
                "map.get" => {
                    let k = key(&a(0)?)?;
                    Ok(Value::option(m.borrow().get(&k).cloned()))
                }
                "map.contains_key" => {
                    let k = key(&a(0)?)?;
                    Ok(Value::Bool(m.borrow().get(&k).is_some()))
                }
                "map.insert" => {
                    let kv = a(0)?;
                    let k = key(&kv)?;
                    let old = m.borrow_mut().insert(k, kv, a(1)?.copied());
                    Ok(Value::option(old))
                }
                _ => {
                    let k = key(&a(0)?)?;
                    let old = m.borrow_mut().remove(&k);
                    Ok(Value::option(old))
                }
            }
        }

        // ---- numbers and chars
        "int.abs" => as_int(&r, span)?
            .checked_abs()
            .map(Value::Int)
            .ok_or(())
            .or_else(|_| err(span, "integer overflow in `abs`")),
        "int.pow" => {
            let e = as_int(&a(0)?, span)?;
            let b = as_int(&r, span)?;
            u32::try_from(e)
                .ok()
                .and_then(|e| b.checked_pow(e))
                .map(Value::Int)
                .ok_or(())
                .or_else(|_| err(span, "integer overflow in `pow`"))
        }
        "int.min" => Ok(Value::Int(as_int(&r, span)?.min(as_int(&a(0)?, span)?))),
        "int.max" => Ok(Value::Int(as_int(&r, span)?.max(as_int(&a(0)?, span)?))),
        "float.sqrt" | "float.abs" | "float.floor" | "float.ceil" | "float.round" | "float.ieee_eq" | "float.min"
        | "float.max" | "float.total_cmp" => {
            let Value::Float(x) = r else { return err(span, format!("`{}` needs a float", &name[6..])) };
            let other = || match a(0) {
                Ok(Value::Float(y)) => Ok(y),
                Ok(v) => err(span, format!("expected a float, found {}", v.type_name())),
                Err(e) => Err(e),
            };
            Ok(match name {
                "float.sqrt" => Value::Float(x.sqrt()),
                "float.abs" => Value::Float(x.abs()),
                "float.floor" => Value::Float(x.floor()),
                "float.ceil" => Value::Float(x.ceil()),
                "float.round" => Value::Float(x.round()),
                "float.ieee_eq" => Value::Bool(x == other()?),
                "float.min" => Value::Float(x.min(other()?)),
                "float.max" => Value::Float(x.max(other()?)),
                _ => Value::Int(match x.total_cmp(&other()?) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }),
            })
        }
        "char.is_digit" | "char.is_alphabetic" | "char.is_whitespace" | "char.is_uppercase" | "char.is_lowercase"
        | "char.to_digit" | "char.lower" | "char.upper" => {
            let Value::Char(c) = r else { return err(span, "expected a char") };
            Ok(match name {
                "char.is_digit" => Value::Bool(c.is_ascii_digit()),
                "char.is_alphabetic" => Value::Bool(c.is_alphabetic()),
                "char.is_whitespace" => Value::Bool(c.is_whitespace()),
                "char.is_uppercase" => Value::Bool(c.is_uppercase()),
                "char.is_lowercase" => Value::Bool(c.is_lowercase()),
                "char.to_digit" => Value::option(c.to_digit(10).map(|d| Value::Int(d as i64))),
                "char.lower" => Value::Char(c.to_ascii_lowercase()),
                _ => Value::Char(c.to_ascii_uppercase()),
            })
        }
        n if n.ends_with(".from") || n.ends_with(".try_from") => {
            let ty = n.split('.').next().unwrap();
            let v = a(0)?;
            let try_ = n.ends_with(".try_from");
            if matches!(ty, "f32" | "f64") {
                return match v {
                    Value::Int(i) => Ok(Value::Float(i as f64)),
                    Value::Float(f) => Ok(Value::Float(f)),
                    other => err(span, format!("`{ty}.from` can't take a {}", other.type_name())),
                };
            }
            if ty == "char" {
                return match v {
                    Value::Int(i) => match u32::try_from(i).ok().and_then(char::from_u32) {
                        Some(c) => Ok(if try_ { Value::ok(Value::Char(c)) } else { Value::Char(c) }),
                        None if try_ => Ok(Value::err(Value::str(format!("{i} is not a character")))),
                        None => err(span, format!("{i} is not a character")),
                    },
                    other => err(span, format!("`char.from` can't take a {}", other.type_name())),
                };
            }
            let (lo, hi) = int_bounds(ty).unwrap();
            let n: i128 = match v {
                Value::Int(i) => i as i128,
                Value::Char(c) => c as i128,
                Value::Bool(b) => b as i128,
                other => return err(span, format!("`{ty}.from` can't take a {}", other.type_name())),
            };
            let fits = n >= lo && n <= hi;
            if try_ {
                Ok(if fits {
                    Value::ok(Value::Int(n as i64))
                } else {
                    Value::err(Value::str(format!("{n} doesn't fit in {ty}")))
                })
            } else if fits {
                Ok(Value::Int(n as i64))
            } else {
                err(span, format!("{n} doesn't fit in {ty}: use `{ty}.try_from`"))
            }
        }

        // ---- Option and Result
        "opt.is_some" | "opt.is_none" | "res.is_ok" | "res.is_err" => {
            let Value::Variant(v) = &r else { unreachable!() };
            Ok(Value::Bool(match name {
                "opt.is_some" => v.name == "Some",
                "opt.is_none" => v.name == "None",
                "res.is_ok" => v.name == "Ok",
                _ => v.name == "Err",
            }))
        }
        "opt.unwrap" | "res.unwrap" | "opt.expect" | "res.expect" => {
            let Value::Variant(v) = &r else { unreachable!() };
            if matches!(v.name.as_str(), "Some" | "Ok") {
                return Ok(v.fields.borrow()[0].clone());
            }
            let msg =
                if name.ends_with("expect") { display(&a(0)?) } else { format!("called `unwrap` on {}", debug(&r)) };
            err(span, msg)
        }
        "opt.unwrap_or" | "res.unwrap_or" => {
            let Value::Variant(v) = &r else { unreachable!() };
            if matches!(v.name.as_str(), "Some" | "Ok") {
                return Ok(v.fields.borrow()[0].clone());
            }
            a(0)
        }
        "opt.unwrap_or_else" => {
            let Value::Variant(v) = &r else { unreachable!() };
            if v.name == "Some" {
                return Ok(v.fields.borrow()[0].clone());
            }
            it.apply(&a(0)?, vec![(None, Value::Unit)], span)
        }
        "opt.map" | "res.map" | "res.map_err" => {
            let Value::Variant(v) = &r else { unreachable!() };
            let hit = match name {
                "opt.map" => v.name == "Some",
                "res.map" => v.name == "Ok",
                _ => v.name == "Err",
            };
            if !hit {
                return Ok(r.clone());
            }
            let inner = v.fields.borrow()[0].clone();
            let mapped = it.apply(&a(0)?, vec![(None, inner)], span)?;
            Ok(Value::variant(&v.name, vec![mapped]))
        }

        // ---- files and input
        "Fs.read" => {
            let path = as_str(&a(0)?, span)?;
            Ok(match std::fs::read_to_string(&path) {
                Ok(s) => Value::ok(Value::str(s)),
                Err(e) => Value::err(Value::str(e.to_string())),
            })
        }
        "Fs.write" => {
            let path = as_str(&a(0)?, span)?;
            let data = display(&a(1)?);
            Ok(match std::fs::write(&path, data) {
                Ok(()) => Value::ok(Value::Unit),
                Err(e) => Value::err(Value::str(e.to_string())),
            })
        }
        "Io.read_line" => {
            it.flush();
            let mut line = String::new();
            Ok(match std::io::stdin().read_line(&mut line) {
                Ok(0) => Value::none(),
                Ok(_) => Value::some(Value::str(line.trim_end_matches(['\n', '\r']))),
                Err(e) => Value::err(Value::str(e.to_string())),
            })
        }
        _ => err(span, format!("`{name}` isn't available in the interpreter")),
    }
}
