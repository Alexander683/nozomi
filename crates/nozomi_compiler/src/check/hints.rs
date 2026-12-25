//! What someone most likely meant by a method or function that isn't there.

use super::members::{builtin_key, builtin_method};
use super::{edit_distance, Checker, Ty};

/// Methods of built-in types, which have no list.
const BUILT_IN: &str =
    "len is_empty lower upper trim trim_start trim_end lines words chars bytes parse clone push_str push pop first last \
    contains starts_with ends_with split replace repeat find get insert remove swap map filter fold any all join zip \
    sort sort_by sort_with extend take skip sum min max reverse enumerate keys values contains_key abs pow sqrt floor \
    ceil round is_digit is_alphabetic is_alphanumeric is_whitespace is_uppercase is_lowercase to_digit is_some is_none unwrap expect \
    unwrap_or unwrap_or_else is_ok is_err map_err";

/// Names from other languages. Several can be right: the type decides.
fn known_as(name: &str) -> &'static [&'static str] {
    match name {
        "length" | "size" | "count" | "num_items" => &["len"],
        "empty" => &["is_empty"],
        "to_upper" | "to_uppercase" | "upcase" | "to_ascii_uppercase" | "uppercase" => &["upper"],
        "to_lower" | "to_lowercase" | "downcase" | "to_ascii_lowercase" | "lowercase" => &["lower"],
        "strip" => &["trim"],
        "lstrip" => &["trim_start"],
        "rstrip" => &["trim_end"],
        "is_alnum" | "is_ascii_alphanumeric" => &["is_alphanumeric"],
        "append" | "add" | "push_back" => &["push", "push_str", "insert"],
        "concat" => &["push_str", "extend"],
        "has" | "has_key" | "include" | "includes" | "contains" | "mem" => &["contains", "contains_key"],
        "reduce" | "fold_left" | "inject" => &["fold"],
        "select" => &["filter"],
        "index_of" => &["position", "find"],
        "is_numeric" | "is_ascii_digit" => &["is_digit"],
        "is_alpha" | "is_letter" | "is_ascii_alphabetic" => &["is_alphabetic"],
        "is_space" => &["is_whitespace"],
        "is_upper" => &["is_uppercase"],
        "is_lower" => &["is_lowercase"],
        "delete" | "erase" => &["remove"],
        "entries" | "items" | "to_list" | "to_array" | "to_vec" => &["to_vector"],
        "dequeue" => &["pop_front"],
        "enqueue" => &["push_back"],
        "peek" => &["first", "last"],
        "sort_unstable" => &["sort"],
        "sort_by_key" => &["sort_by"],
        _ => &[],
    }
}

/// What Nozomi calls a word of another language.
pub(super) fn own_word(name: &str) -> Option<&'static str> {
    match name {
        "continue" => Some("next"),
        "println" | "puts" | "printf" => Some("print"),
        "eprintln" => Some("eprint"),
        _ => None,
    }
}

impl Checker<'_> {
    pub(super) fn member_hint(&self, t: &Ty, name: &str) -> Option<String> {
        let Ty::Con(tn, _) = t else { return None };
        let has = |m: &str| self.has_method(tn, m) || builtin_method(builtin_key(tn), m).is_some();
        if let Some(m) = known_as(name).iter().find(|m| has(m)) {
            return Some(format!("it is called `{m}`"));
        }
        match name {
            "to_string" | "to_s" | "to_str" => return Some("write `\"#{x}\"`, which makes text of any value".into()),
            "iter" | "into_iter" | "iter_mut" | "collect" | "copied" | "cloned" | "as_str" | "to_owned" | "to_vec" => {
                return Some(format!("leave out `.{name}`"));
            }
            "each" | "for_each" => return Some("write a `for` loop".into()),
            _ => {}
        }
        let fields = self.structs.get(tn).into_iter().flat_map(|s| s.fields.iter().map(|f| f.0.as_str()));
        let methods = self.methods.get(tn).into_iter().flatten().map(|m| m.0.as_str());
        let near = nearest(name, fields.chain(methods).chain(BUILT_IN.split_whitespace().filter(|m| has(m))));
        if let Some(near) = near {
            return Some(format!("did you mean `{near}`?"));
        }
        let shown = self.show(t);
        let module = shown.split('<').next()?;
        crate::link::library_modules()
            .any(|m| m == module)
            .then(|| format!("`nozomi guide {module}` shows what it has"))
    }

    pub(super) fn function_hint(&self, of: &str, name: &str) -> Option<String> {
        match (of, name) {
            ("Io", _) => Some("`Io.read_all.lines` has every line, and `Io.read_line` reads the next one".into()),
            _ => {
                let functions = self.methods.get(of).into_iter().flatten().map(|m| m.0.as_str());
                nearest(name, functions).map(|near| format!("did you mean `{of}.{near}`?"))
            }
        }
    }
}

/// The name closest to `name`, if one is a typo away.
pub(super) fn nearest<'n>(name: &str, names: impl Iterator<Item = &'n str>) -> Option<&'n str> {
    names
        .map(|other| (edit_distance(name, other), other))
        .filter(|(distance, _)| *distance <= 2 && distance * 2 <= name.len())
        .min()
        .map(|(_, other)| other)
}
