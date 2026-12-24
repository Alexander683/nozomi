//! The items of a crate as Nozomi declarations.
//!
//! Only what a program can reach is read: the items it names, the types in
//! their signatures, and the methods whose names appear in the program.

use super::cargo::{find_manifest, std_docs, Package};
use super::docs::{id, ids, inner, name, Docs, Id};
use super::*;
use crate::ast::*;
use crate::json::Json;
use std::collections::HashSet;
use std::path::Path as File;
use std::rc::Rc;

/// Why something can't be used, for the message of an error.
type Refused = String;

/// An error for a `use` line: a message and a help line.
pub type Problem = (String, Option<String>);

pub enum Found {
    Function(String),
    Struct(String),
    /// An enum or a trait.
    Type(String),
}

pub struct Importer {
    /// The file the program starts at.
    program: String,
    package: Option<Package>,
    /// Cargo couldn't build the crates, and an error says so.
    pub failed: bool,
    docs: HashMap<String, Rc<Docs>>,
    crates: Crates,
    /// The Nozomi name of each type, by where it was declared.
    names: HashMap<Vec<String>, String>,
    /// Where each type is described, by its Nozomi name.
    homes: HashMap<String, (Rc<Docs>, Id)>,
    queue: Vec<Pending>,
    /// The traits the program names: their methods work on Nozomi's types too.
    traits: Vec<Pending>,
    /// The impls of operators that are done, by crate.
    operators: HashSet<(String, Id)>,
    /// How many each operator has.
    versions: HashMap<String, usize>,
    items: Vec<Stmt>,
    /// The types that the program names.
    named: HashSet<String>,
    shapes: HashMap<String, Type>,
    /// Methods that can't be used, by full name, and why.
    refused: HashMap<String, Refused>,
    /// The `use` line being read.
    span: Span,
}

#[derive(Default)]
pub struct Imported {
    pub items: Vec<Stmt>,
    pub refused: HashMap<String, Refused>,
    /// The types that the program never names.
    pub unnamed: HashSet<String>,
    pub shapes: HashMap<String, Type>,
    pub crates: Crates,
}

struct Pending {
    name: String,
    docs: Rc<Docs>,
    id: Id,
    span: Span,
}

/// What the names in a signature mean.
#[derive(Clone)]
struct Scope {
    docs: Rc<Docs>,
    self_ty: Option<RustTy>,
    types: HashMap<String, RustTy>,
    /// `Self::Item`
    associated: HashMap<String, RustTy>,
}

/// A trait bound: the trait's name, its number and what is in its brackets.
struct Bounded<'j> {
    trait_: String,
    id: Option<Id>,
    args: Option<&'j Json>,
}

/// Traits whose methods Nozomi has its own way to call. `Borrow` would hide
/// the `borrow` of a `RefCell` in an `Rc`.
const OWN_WAY: &[&str] = &[
    "Clone",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
    "Debug",
    "Display",
    "Drop",
    "Error",
    "Borrow",
    "BorrowMut",
];
/// Types of Rust's library that Nozomi has its own for.
const OWN_TYPES: &[(&str, &str)] = &[
    ("String", "String"),
    ("Vec", "Vector"),
    ("Option", "Option"),
    ("Result", "Result"),
    ("HashMap", "Map"),
    ("Range", "Range"),
    ("Path", "String"),
    ("PathBuf", "String"),
    ("OsStr", "String"),
    ("OsString", "String"),
];
const STD: &[&str] = &["core", "alloc", "std"];

impl Importer {
    pub fn new(program: &str) -> Importer {
        Importer {
            program: program.into(),
            package: None,
            failed: false,
            docs: HashMap::new(),
            crates: Crates::default(),
            names: HashMap::new(),
            homes: HashMap::new(),
            queue: Vec::new(),
            traits: Vec::new(),
            operators: HashSet::new(),
            versions: HashMap::new(),
            items: Vec::new(),
            named: HashSet::new(),
            shapes: HashMap::new(),
            refused: HashMap::new(),
            span: 0..0,
        }
    }

    /// Build the crates of the package that the program is in.
    fn build(&mut self) -> Result<(), Problem> {
        let Some(manifest) = find_manifest(File::new(&self.program)) else {
            return Err((
                "there is no `package.toml` that says which Rust crates to use".into(),
                Some("add one next to the program, with a line for each crate: `[rust]` and `regex = \"1\"`".into()),
            ));
        };
        let package = Package::build(manifest).map_err(|e| {
            (format!("Cargo can't build the Rust crates:\n{e}"), Some("see `[rust]` in `package.toml`".into()))
        })?;
        self.crates.libraries = package.libraries.clone();
        self.package = Some(package);
        Ok(())
    }
    /// Does `[rust]` list this crate?
    fn lists(&self, krate: &str) -> bool {
        self.package.as_ref().is_some_and(|p| p.names().any(|n| n == krate))
    }

    /// The item that `regex.Regex.new` starts with, and how many of the names
    /// it took.
    pub fn resolve(&mut self, path: &[&str], span: &Span) -> Result<(Found, usize), Problem> {
        self.span = span.clone();
        let krate = path[0];
        if matches!(krate, "core" | "alloc") {
            return Err((format!("`Rust.{krate}` is a part of `Rust.std`"), Some("write `Rust.std`".into())));
        }
        if krate != "std" && self.package.is_none() {
            self.build().inspect_err(|_| self.failed = true)?;
        }
        if krate != "std" && !self.lists(krate) {
            return Err((
                format!("`package.toml` doesn't list a Rust crate `{krate}`"),
                Some(format!("add it under `[rust]`, as in `{krate} = \"1\"`")),
            ));
        }
        let mut docs =
            self.docs(krate).map_err(|e| (format!("`rustdoc` can't read the crate `{krate}`:\n{e}"), None))?;
        // Where the item is in `docs`, and how the program names it.
        let mut at = krate.to_string();
        let mut seen = at.clone();
        for (i, part) in path.iter().enumerate().skip(1) {
            let inside = at.clone();
            at = format!("{at}::{part}");
            seen = format!("{seen}.{part}");
            let kind = |id: Id| docs.declared(id).map(|d| d.kind.as_str()).unwrap_or("");
            let mut ids = docs.at(&at).iter().copied();
            let Some(id) = ids.clone().find(|id| kind(*id) != "macro").or(ids.next()) else {
                let near = docs.names_in(&inside).find(|n| n.eq_ignore_ascii_case(part));
                return Err((format!("the Rust crate has no `{seen}`"), near.map(|n| format!("did you mean `{n}`?"))));
            };
            let full = format!("Rust.{seen}");
            if let Some((_, own)) = OWN_TYPES.iter().find(|(t, _)| krate == "std" && t == part && kind(id) != "module")
            {
                return Err((
                    format!("`{full}` is `{own}` in Nozomi"),
                    Some(format!("use `{own}`: calls of Rust convert it")),
                ));
            }
            let refused = |what: &str| Err((format!("`{full}` is {what}, which can't be used yet"), None));
            let found = match kind(id) {
                "module" => {
                    // `std::rc` is a module of `alloc`.
                    if let Some(d) = docs.declared(id).filter(|d| !d.own) {
                        at = d.path.join("::");
                        docs = self.docs(&d.path[0]).map_err(|e| (e, None))?;
                    }
                    continue;
                }
                "function" => {
                    if !self.crates.fns.contains_key(&full) {
                        self.function(&docs, id, &full, &seen.replace('.', "::"))
                            .map_err(|why| (format!("`{full}` can't be used yet: {why}"), None))?;
                    }
                    Found::Function(full)
                }
                "struct" => {
                    let name = self.type_name(&docs, id).map_err(|why| (why, None))?;
                    self.constructor(&docs, id, &name);
                    Found::Struct(name)
                }
                "enum" => Found::Type(self.type_name(&docs, id).map_err(|why| (why, None))?),
                "trait" => {
                    let (docs, id) = self.origin(&docs, id).map_err(|why| (why, None))?;
                    if !self.traits.iter().any(|t| t.id == id && t.docs.name == docs.name) {
                        self.traits.push(Pending { name: seen.replace('.', "::"), docs, id, span: span.clone() });
                    }
                    Found::Type(full)
                }
                "macro" | "proc_macro" | "proc_attribute" | "proc_derive" => return refused("a macro"),
                "constant" | "static" => {
                    if !self.crates.fns.contains_key(&full) {
                        self.constant(&docs, id, &full, &seen.replace('.', "::"))
                            .map_err(|why| (format!("`{full}` can't be used yet: {why}"), None))?;
                    }
                    Found::Function(full)
                }
                "type_alias" => {
                    let known = self.alias(&docs, id);
                    match known.map_err(|why| (format!("`{full}` can't be used yet: {why}"), None))? {
                        RustTy::Named(name, args) if args.iter().all(|a| matches!(a, RustTy::Param(_))) => {
                            if self.crates.types[&name].is_struct {
                                Found::Struct(name)
                            } else {
                                Found::Type(name)
                            }
                        }
                        t => {
                            let own = crate::print::ty(&written_type(&t)).replace("Rust.", "");
                            return Err((
                                format!("`{full}` is another name for `{own}`"),
                                Some(format!("write `{own}` instead")),
                            ));
                        }
                    }
                }
                other => return refused(&format!("a {other}")),
            };
            if let Found::Struct(name) | Found::Type(name) = &found {
                self.named.insert(name.clone());
            }
            return Ok((found, i + 1));
        }
        Err((format!("`{seen}` is a whole module"), Some(format!("name something in it, as in `use Rust.{seen}.…`"))))
    }

    fn docs(&mut self, name: &str) -> Result<Rc<Docs>, String> {
        if let Some(d) = self.docs.get(name) {
            return Ok(d.clone());
        }
        let text = match &self.package {
            _ if STD.contains(&name) => std_docs(name)?,
            Some(package) => package.docs(name)?,
            None => return Err(format!("there is no crate `{name}`")),
        };
        let docs = Docs::read(name, &text).ok_or("this version of its JSON is unknown")?;
        let docs = Rc::new(docs);
        self.docs.insert(name.to_string(), docs.clone());
        Ok(docs)
    }

    /// The declarations, once the whole program is known. `members` holds
    /// every `.name` in it.
    pub fn finish(mut self, members: &HashSet<String>) -> Imported {
        for t in std::mem::take(&mut self.traits) {
            self.span = t.span.clone();
            self.trait_methods(&t, members);
        }
        while !self.queue.is_empty() {
            while let Some(p) = self.queue.pop() {
                self.span = p.span.clone();
                self.define(&p, members);
            }
            // What an operator returns may be one more type.
            self.operators(members);
        }
        let unnamed = self.crates.types.keys().filter(|n| !self.named.contains(*n)).cloned().collect();
        Imported { items: self.items, refused: self.refused, unnamed, shapes: self.shapes, crates: self.crates }
    }

    // ------------------------------------------------------------- types

    /// The Nozomi name of a type of a crate: `Rust.regex.Match`.
    fn type_name(&mut self, docs: &Rc<Docs>, id: Id) -> Result<String, Refused> {
        let declared = docs.declared(id).ok_or("rustdoc doesn't describe one of its types")?;
        if let Some(n) = self.names.get(&declared.path) {
            return Ok(n.clone());
        }
        let short = declared.path.last().cloned().unwrap_or_default();
        if !matches!(declared.kind.as_str(), "struct" | "enum") {
            return Err(format!("`{short}` is a {}", declared.kind));
        }
        // Another crate's type, seen through this one.
        let origin = if declared.own { docs.clone() } else { self.docs(&declared.path[0])? };
        let own_id = if declared.own { Some(id) } else { origin.find(&declared.path) };
        let own_id = own_id.ok_or_else(|| format!("`{short}` is private"))?;
        let is_std = STD.contains(&origin.name.as_str());
        let public = if is_std {
            // `alloc::rc::Rc` is `std::rc::Rc`.
            origin.public(own_id).and_then(|p| p.split_once("::")).map(|p| format!("std::{}", p.1))
        } else {
            let listed = self.lists(&origin.name);
            docs.public(id).or_else(|| origin.public(own_id).filter(|_| listed)).map(String::from)
        };
        let Some(public) = public else {
            return Err(format!(
                "the type `{short}` can't be named: it is private, or in a crate that `[rust]` doesn't list"
            ));
        };
        let name = format!("Rust.{}", public.replace("::", "."));
        self.names.insert(declared.path.clone(), name.clone());
        let ty = RustType {
            path: format!("::{public}"),
            lifetimes: 0,
            is_struct: declared.kind == "struct",
            clone: false,
            display: false,
            fields: HashMap::new(),
            partial: HashSet::new(),
        };
        self.crates.types.insert(name.clone(), ty);
        self.homes.insert(name.clone(), (origin.clone(), own_id));
        self.queue.push(Pending { name: name.clone(), docs: origin, id: own_id, span: self.span.clone() });
        Ok(name)
    }

    fn ty(&mut self, t: &Json, scope: &Scope) -> Result<RustTy, Refused> {
        let (kind, data) = t.only().ok_or("a type is unknown")?;
        let part = |key: &str| data.get(key).ok_or("a type is unknown");
        Ok(match kind {
            "primitive" => match data.str().unwrap_or("") {
                "str" => RustTy::Text(Text::Str),
                "never" => return Err("it never returns".into()),
                p @ ("i128" | "u128") => RustTy::Wide(p.into()),
                p @ ("f16" | "f128") => return Err(format!("Nozomi has no `{p}`")),
                p => RustTy::Prim(p.into()),
            },
            "generic" => match data.str().unwrap_or("") {
                "Self" => scope.self_ty.clone().ok_or("its `Self` is unknown")?,
                p => scope.types.get(p).cloned().unwrap_or_else(|| RustTy::Param(p.into())),
            },
            "tuple" if data.items().is_empty() => RustTy::Unit,
            "tuple" => RustTy::Tuple(data.items().iter().map(|t| self.ty(t, scope)).collect::<Result<_, _>>()?),
            "slice" => RustTy::Slice(self.ty(data, scope)?.boxed()),
            "array" => {
                let len = part("len")?.str().unwrap_or("");
                if len.parse::<usize>().is_err() {
                    return Err("it has an array whose length is a parameter".into());
                }
                RustTy::Array(self.ty(part("type")?, scope)?.boxed(), len.into())
            }
            "borrowed_ref" => {
                let mutable = part("is_mutable")?.is_true();
                RustTy::Ref(mutable, self.ty(part("type")?, scope)?.boxed())
            }
            "impl_trait" => {
                let bounds: Vec<&Json> = data.items().iter().collect();
                match self.from_bounds(&bounds, scope)? {
                    Some(t) => t,
                    None => return Err("it uses an `impl Trait` that Nozomi has no type for".into()),
                }
            }
            "dyn_trait" => {
                let traits = part("traits")?.items();
                let named = |n: &str| {
                    traits.iter().any(|t| t.get("trait").and_then(|t| t.get("path")).and_then(Json::str) == Some(n))
                };
                // `Any` is what a thread that stopped leaves behind.
                let errors = ["Error", "std::error::Error", "core::error::Error", "error::Error", "Any"];
                if errors.iter().any(|n| named(n)) {
                    return Ok(RustTy::Error);
                }
                match self.from_bounds(&traits.iter().collect::<Vec<_>>(), scope)? {
                    Some(t @ RustTy::Fn(..)) => t,
                    _ => return Err("it uses a `dyn Trait`".into()),
                }
            }
            "qualified_path" => {
                let of_self = part("self_type")?.get("generic").and_then(Json::str) == Some("Self");
                let name = part("name")?.str().unwrap_or("");
                match scope.associated.get(name).filter(|_| of_self) {
                    Some(t) => t.clone(),
                    None => match self.ty(part("self_type")?, scope) {
                        Ok(RustTy::Iter(t)) if name == "Item" => *t,
                        _ => return Err(format!("it uses the associated type `{name}`")),
                    },
                }
            }
            "resolved_path" => self.named(data, scope)?,
            "raw_pointer" => return Err("it uses a raw pointer".into()),
            "function_pointer" => {
                let sig = part("sig")?;
                let inputs = sig.get("inputs").map(|i| i.items()).unwrap_or_default();
                let inputs = inputs.iter().filter_map(|i| i.items().get(1));
                let ps = inputs.map(|t| self.ty(t, scope)).collect::<Result<_, _>>()?;
                let ret = sig.has("output").map_or(Ok(RustTy::Unit), |t| self.ty(t, scope))?;
                RustTy::Fn(ps, ret.boxed())
            }
            other => return Err(format!("it uses a type Nozomi doesn't have ({other})")),
        })
    }

    /// The types between a path's `<` and `>`.
    fn args(&mut self, path: &Json, scope: &Scope) -> Result<Vec<RustTy>, Refused> {
        let args = path.has("args").and_then(|a| a.get("angle_bracketed")).and_then(|a| a.get("args"));
        let mut out = Vec::new();
        for a in args.map(|a| a.items()).unwrap_or_default() {
            match a.only() {
                Some(("type", t)) => out.push(self.ty(t, scope)?),
                Some(("const", _)) => return Err("it has a type with a number as a parameter".into()),
                _ => {}
            }
        }
        Ok(out)
    }

    fn named(&mut self, path: &Json, scope: &Scope) -> Result<RustTy, Refused> {
        let id = path.get("id").and_then(id).ok_or("a type is unknown")?;
        let declared = scope.docs.declared(id).ok_or("rustdoc doesn't describe one of its types")?;
        let short = declared.path.last().map(|s| s.as_str()).unwrap_or("");
        if STD.contains(&declared.path[0].as_str()) {
            let mut args = self.args(path, scope)?.into_iter();
            let mut next = || args.next().ok_or("a type is unknown").map(RustTy::boxed);
            let known = match short {
                "String" => RustTy::Text(Text::String),
                "Path" => RustTy::Text(Text::Path),
                "PathBuf" => RustTy::Text(Text::PathBuf),
                "OsStr" => RustTy::Text(Text::OsStr),
                "OsString" => RustTy::Text(Text::OsString),
                "Vec" => RustTy::Vec(next()?),
                "Option" => RustTy::Option(next()?),
                "Range" if declared.path[1] == "ops" => RustTy::Range(next()?),
                "Result" if declared.path[1] == "result" => RustTy::Result(next()?, next()?),
                "Box" => match *next()? {
                    RustTy::Error => RustTy::Error,
                    RustTy::Text(_) | RustTy::Slice(_) => return Err("it uses a boxed slice".into()),
                    t => RustTy::Box(t.boxed()),
                },
                "Cow" => match *next()? {
                    RustTy::Text(Text::Str) => RustTy::Text(Text::Cow),
                    _ => return Err("it uses a `Cow` of something other than text".into()),
                },
                "HashMap" => RustTy::Map(next()?, next()?),
                n if n.ends_with("Error") => RustTy::Error,
                _ => RustTy::Unit,
            };
            if known != RustTy::Unit {
                return Ok(known);
            }
        }
        if declared.kind == "type_alias" {
            let args = self.args(path, scope)?;
            let origin = if declared.own { scope.docs.clone() } else { self.docs(&declared.path[0])? };
            let own_id = if declared.own { Some(id) } else { origin.find(&declared.path) };
            let item = own_id.and_then(|id| origin.item(id)).ok_or_else(|| format!("`{short}` is private"))?;
            let (_, alias) = inner(item);
            let types = type_params(alias).into_iter().map(|p| p.0).zip(args).collect();
            let scope = Scope { docs: origin.clone(), self_ty: None, types, associated: HashMap::new() };
            return self.ty(alias.get("type").ok_or("a type is unknown")?, &scope);
        }
        let name = self.type_name(&scope.docs, id)?;
        let mut args = self.args(path, scope)?;
        if !args.is_empty() {
            // A parameter with a default keeps it.
            let origin = if declared.own { scope.docs.clone() } else { self.docs(&declared.path[0])? };
            let own_id = if declared.own { Some(id) } else { origin.find(&declared.path) };
            if let Some(item) = own_id.and_then(|id| origin.item(id)) {
                args.truncate(type_params(inner(item).1).iter().filter(|p| !p.1).count());
            }
        }
        Ok(RustTy::Named(name, args))
    }

    /// The type that a list of bounds comes down to: a function, a list, text
    /// or a range. `None` when any type with those traits will do.
    fn from_bounds(&mut self, bounds: &[&Json], scope: &Scope) -> Result<Option<RustTy>, Refused> {
        for b in bounds.iter().filter_map(|b| bound(b)) {
            let brackets = b.args.and_then(|a| a.get("angle_bracketed"));
            let first = |s: &mut Self| -> Option<RustTy> {
                let t = brackets?.get("args")?.items().iter().find_map(|a| a.get("type"))?;
                s.ty(t, scope).ok()
            };
            match b.trait_.as_str() {
                "Fn" | "FnMut" | "FnOnce" => {
                    let Some(shape) = b.args.and_then(|a| a.get("parenthesized")) else { continue };
                    let inputs = shape.get("inputs").map(|i| i.items()).unwrap_or_default();
                    let ps = inputs.iter().map(|t| self.ty(t, scope)).collect::<Result<_, _>>()?;
                    let ret = match shape.has("output") {
                        Some(t) => self.ty(t, scope)?,
                        None => RustTy::Unit,
                    };
                    return Ok(Some(RustTy::Fn(ps, ret.boxed())));
                }
                "IntoIterator" | "Iterator" | "DoubleEndedIterator" | "ExactSizeIterator" => {
                    let constraints =
                        brackets.and_then(|a| a.get("constraints")).map(|c| c.items()).unwrap_or_default();
                    let item = constraints
                        .iter()
                        .find(|c| c.get("name").and_then(Json::str) == Some("Item"))
                        .and_then(|c| c.get("binding")?.get("equality")?.get("type"));
                    if let Some(item) = item {
                        return Ok(Some(RustTy::Iter(self.ty(item, scope)?.boxed())));
                    }
                }
                "AsRef" => {
                    if let Some(RustTy::Text(_)) = first(self) {
                        return Ok(Some(RustTy::Ref(false, RustTy::Text(Text::Str).boxed())));
                    }
                }
                "Into" => {
                    if let Some(RustTy::Text(_)) = first(self) {
                        return Ok(Some(RustTy::Text(Text::String)));
                    }
                }
                _ => {
                    if b.id.is_some_and(|id| only_ranges(&scope.docs, id)) {
                        if let Some(t) = first(self) {
                            return Ok(Some(RustTy::AnyRange(t.boxed())));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    // ------------------------------------------------------------- functions

    fn function(&mut self, docs: &Rc<Docs>, id: Id, full: &str, path: &str) -> Result<(), Refused> {
        let (origin, id) = self.origin(docs, id)?;
        let item = origin.item(id).ok_or("rustdoc doesn't describe it")?;
        let scope = Scope { docs: origin.clone(), self_ty: None, types: HashMap::new(), associated: HashMap::new() };
        let (def, f) = self.signature(item, full, Path::Free(format!("::{path}")), &scope)?;
        self.crates.fns.insert(full.into(), vec![f]);
        self.items.push(Stmt::Fns { rec: false, fns: vec![def] });
        Ok(())
    }

    /// The crate an item is from: others can show it too.
    fn origin(&mut self, docs: &Rc<Docs>, id: Id) -> Result<(Rc<Docs>, Id), Refused> {
        let declared = docs.declared(id).ok_or("rustdoc doesn't describe it")?;
        if declared.own {
            return Ok((docs.clone(), id));
        }
        let origin = self.docs(&declared.path[0])?;
        let own_id = origin.find(&declared.path).ok_or("rustdoc doesn't describe it")?;
        Ok((origin, own_id))
    }

    fn constant(&mut self, docs: &Rc<Docs>, id: Id, full: &str, path: &str) -> Result<(), Refused> {
        let (docs, id) = self.origin(docs, id)?;
        let (kind, data) = inner(docs.item(id).ok_or("rustdoc doesn't describe it")?);
        if data.get("is_mutable").is_some_and(Json::is_true) {
            return Err("any thread may change it".into());
        }
        let scope = Scope { docs: docs.clone(), self_ty: None, types: HashMap::new(), associated: HashMap::new() };
        let mut t = self.ty(data.get("type").ok_or("a type is unknown")?, &scope)?;
        let mut path = format!("::{path}");
        if kind == "static" && !t.holds_borrow() {
            // Everyone shares it.
            t = RustTy::Ref(false, t.boxed());
            path = format!("&{path}");
        }
        let (def, f) = self.value(full, Path::Free(path), t);
        self.crates.fns.insert(full.into(), vec![f]);
        self.items.push(Stmt::Fns { rec: false, fns: vec![def] });
        Ok(())
    }

    /// A constant is a function without parameters to the checker.
    fn value(&self, name: &str, path: Path, ret: RustTy) -> (FnDef, RustFn) {
        let def = self.declaration(name, &[], &ret);
        (def, RustFn { path, params: vec![], ret, generics: vec![], is_unsafe: false, is_value: true })
    }

    fn declaration(&self, name: &str, params: &[RustTy], ret: &RustTy) -> FnDef {
        FnDef {
            is_unsafe: false,
            name: name.into(),
            generics: vec![],
            receiver: None,
            unit_param: params.is_empty(),
            params: params.iter().enumerate().map(|(i, t)| self.param(format!("x{i}"), t)).collect(),
            ret: Some(written_type(ret)),
            body: no_body(),
            span: self.span.clone(),
            bounds: vec![],
        }
    }

    /// `struct Meters(pub f64)` has a function `Meters`.
    fn constructor(&mut self, docs: &Rc<Docs>, id: Id, name: &str) {
        if self.crates.fns.contains_key(name) {
            return;
        }
        let Ok((docs, id)) = self.origin(docs, id) else { return };
        let Some(item) = docs.item(id).filter(|i| !is_non_exhaustive(i)) else { return };
        let data = inner(item).1;
        let generics: Vec<String> = type_params(data).into_iter().filter(|g| !g.1).map(|g| g.0).collect();
        let types: HashMap<_, _> = generics.iter().map(|g| (g.clone(), RustTy::Param(g.clone()))).collect();
        let ret = RustTy::Named(name.into(), generics.iter().map(|g| types[g].clone()).collect());
        let path = Path::Free(self.crates.types[name].path.clone());
        let (def, f) = match data.get("kind") {
            Some(k) if k.str() == Some("unit") => self.value(name, path, ret),
            Some(k) => {
                let Some(parts) = k.get("tuple") else { return };
                let scope = Scope { docs: docs.clone(), self_ty: None, types, associated: HashMap::new() };
                let part = |s: &mut Self, p: &Json| s.ty(inner(docs.item(super::docs::id(p)?)?).1, &scope).ok();
                let params: Option<Vec<RustTy>> = parts.items().iter().map(|p| part(self, p)).collect();
                let Some(params) = params else { return };
                let mut def = self.declaration(name, &params, &ret);
                def.generics = generics.clone();
                let generics = generics.into_iter().map(owned_generic).collect();
                (def, RustFn { path, params, ret, generics, is_unsafe: false, is_value: false })
            }
            None => return,
        };
        self.crates.fns.insert(name.into(), vec![f]);
        self.items.push(Stmt::Fns { rec: false, fns: vec![def] });
    }

    /// The type that a `type` line gives another name.
    fn alias(&mut self, docs: &Rc<Docs>, id: Id) -> Result<RustTy, Refused> {
        let (docs, id) = self.origin(docs, id)?;
        let data = inner(docs.item(id).ok_or("rustdoc doesn't describe it")?).1;
        let types = type_params(data).into_iter().map(|p| (p.0.clone(), RustTy::Param(p.0))).collect();
        let scope = Scope { docs: docs.clone(), self_ty: None, types, associated: HashMap::new() };
        self.ty(data.get("type").ok_or("a type is unknown")?, &scope)
    }

    fn signature(&mut self, item: &Json, name: &str, path: Path, scope: &Scope) -> Result<(FnDef, RustFn), Refused> {
        let (_, data) = inner(item);
        let header = |key: &str| data.get("header").and_then(|h| h.get(key)).is_some_and(Json::is_true);
        if header("is_async") {
            return Err("it is `async`".into());
        }
        let sig = data.get("sig").ok_or("its signature is unknown")?;
        let inputs = sig.get("inputs").map(|i| i.items()).unwrap_or_default();
        let mut scope = scope.clone();
        let mut generics = Vec::new();
        let all = data.get("generics");
        let listed = all.and_then(|g| g.get("params")).map(|p| p.items()).unwrap_or_default();
        if listed.iter().any(|p| p.get("kind").is_some_and(|k| k.get("const").is_some())) {
            return Err("it takes a number as a type parameter".into());
        }
        // Later parameters may name earlier ones, and the other way around:
        // the plain ones are known first.
        let mut open = bounds_of(data);
        for (own, _) in &open {
            scope.types.insert(own.clone(), RustTy::Param(own.clone()));
        }
        for (own, bounds) in &open {
            if let Some(t) = self.from_bounds(bounds, &scope)? {
                scope.types.insert(own.clone(), t);
            }
        }
        // Once more, for the ones that named each other.
        for (own, bounds) in &open {
            match self.from_bounds(bounds, &scope)? {
                Some(t) => drop(scope.types.insert(own.clone(), t)),
                None => generics.push(own.clone()),
            }
        }
        let mut receiver = None;
        let mut params = Vec::new();
        let mut texts = HashMap::new();
        for (i, input) in inputs.iter().enumerate() {
            let [pname, t] = input.items() else { return Err("its signature is unknown".into()) };
            let pname = pname.str().unwrap_or("");
            // `impl Trait` that isn't one of the known shapes is one more
            // type parameter.
            let t = match t.get("impl_trait") {
                Some(bounds) => {
                    let bounds: Vec<&Json> = bounds.items().iter().collect();
                    match self.from_bounds(&bounds, &scope)? {
                        Some(t) => t,
                        None => {
                            let own = format!("Any{i}");
                            generics.push(own.clone());
                            open.push((own.clone(), bounds));
                            RustTy::Param(own)
                        }
                    }
                }
                // Any value will do for a `&dyn Trait` too.
                None => match (self.ty(t, &scope), dyn_param(t)) {
                    (Err(_), Some((around, text))) => {
                        let own = format!("Any{i}");
                        generics.push(own.clone());
                        texts.insert(own.clone(), text);
                        around(RustTy::Param(own).boxed())
                    }
                    (t, _) => t?,
                },
            };
            if i == 0 && pname == "self" {
                receiver = Some(match &t {
                    RustTy::Ref(true, _) => Receiver::RefMut,
                    RustTy::Ref(false, _) => Receiver::Ref,
                    t if Some(t) == scope.self_ty.as_ref() => Receiver::Value,
                    _ => return Err("its `self` is in a box".into()),
                });
            }
            params.push((pname.to_string(), t));
        }
        let ret = match sig.has("output") {
            Some(t) => self.ty(t, &scope)?,
            None => RustTy::Unit,
        };
        let text = |own: &String| {
            let bounds = open.iter().find(|o| o.0 == *own).map(|o| o.1.as_slice()).unwrap_or_default();
            texts.get(own).copied().unwrap_or_else(|| text_as(bounds, ret.mentions(own)))
        };
        let mut shaped = Vec::new();
        for n in &generics {
            let bounds = open.iter().find(|o| o.0 == *n).map(|o| o.1.as_slice()).unwrap_or_default();
            let function = bounds.iter().find_map(|b| self.function_for(&scope.docs, bound(b)?.id?));
            let bounds: Vec<_> = bounds.iter().filter(|b| bound(b).is_none_or(|b| b.trait_ != "Sized")).collect();
            let is_free = bounds.is_empty() && !texts.contains_key(n);
            shaped.push(Generic { name: n.clone(), text: text(n), is_free, function });
        }
        let generics = shaped;
        let mut bounds = Vec::new();
        for g in &generics {
            if let Some(t) = &g.function {
                let key = format!("function {}", self.shapes.len());
                self.shapes.insert(key.clone(), written_type(t));
                bounds.push(Bound { param: g.name.clone(), traits: vec![key] });
            }
        }
        let written = params[receiver.is_some() as usize..]
            .iter()
            .enumerate()
            .map(|(i, (name, t))| {
                self.param(if name.is_empty() || name == "_" { format!("x{i}") } else { name.clone() }, t)
            })
            .collect::<Vec<_>>();
        let def = FnDef {
            is_unsafe: header("is_unsafe"),
            name: name.into(),
            generics: generics.iter().map(|g| g.name.clone()).collect(),
            receiver,
            unit_param: written.is_empty() && receiver.is_none(),
            params: written,
            ret: Some(written_type(&ret)),
            body: no_body(),
            span: self.span.clone(),
            bounds,
        };
        let params = params.into_iter().map(|p| p.1).collect();
        let is_unsafe = def.is_unsafe;
        Ok((def, RustFn { path, params, ret, generics, is_unsafe, is_value: false }))
    }

    /// The function that has this trait, if one does: regex's `Replacer` is
    /// there for text, and for `FnMut(&Captures) -> T`.
    fn function_for(&mut self, docs: &Rc<Docs>, tr: Id) -> Option<RustTy> {
        let (docs, tr) = self.origin(docs, tr).ok().filter(|o| !STD.contains(&o.0.name.as_str()))?;
        for id in ids(inner(docs.item(tr)?).1.get("implementations")) {
            let Some(imp) = docs.item(id).map(|i| inner(i).1) else { continue };
            let Some(of) = imp.get("for").and_then(|f| f.get("generic")).and_then(Json::str) else { continue };
            let bounds = bounds_of(imp);
            let mut scope =
                Scope { docs: docs.clone(), self_ty: None, types: HashMap::new(), associated: HashMap::new() };
            for (p, bounds) in bounds.iter().filter(|b| b.0 != of) {
                // It makes a value of its own, so text is a `String`.
                let t = match self.from_bounds(bounds, &scope) {
                    Ok(Some(RustTy::Ref(false, t))) if matches!(*t, RustTy::Text(_)) => RustTy::Text(Text::String),
                    Ok(Some(t)) => t,
                    _ => continue,
                };
                scope.types.insert(p.clone(), t);
            }
            let bounds = &bounds.iter().find(|b| b.0 == of)?.1;
            if let Ok(Some(t @ RustTy::Fn(..))) = self.from_bounds(bounds, &scope) {
                if !t.any(&|t| matches!(t, RustTy::Param(_))) {
                    return Some(t);
                }
            }
        }
        None
    }

    // ------------------------------------------------------------- traits

    /// The methods of a trait for the types that Nozomi has itself: a list can
    /// `shuffle` because of `impl<T> SliceRandom for [T]`.
    fn trait_methods(&mut self, p: &Pending, members: &HashSet<String>) {
        let Some(about) = p.docs.item(p.id).map(|i| inner(i).1) else { return };
        for id in ids(about.get("implementations")) {
            let Some(imp) = p.docs.item(id).map(|i| inner(i).1) else { continue };
            if !imp.get("is_negative").is_some_and(Json::is_true) {
                // One that can't be used is as good as none.
                let _ = self.trait_methods_for(p, about, imp, members);
            }
        }
    }

    fn trait_methods_for(
        &mut self,
        p: &Pending,
        about: &Json,
        imp: &Json,
        members: &HashSet<String>,
    ) -> Result<(), Refused> {
        let mut scope =
            Scope { docs: p.docs.clone(), self_ty: None, types: HashMap::new(), associated: HashMap::new() };
        let mut bounds = bounds_of(imp);
        for (p, bounds) in &mut bounds {
            let iterates = bounds.iter().filter_map(|b| bound(b)).any(|b| b.trait_ == "Iterator");
            // A method of the trait can have a `T` of its own.
            let own = if iterates { "Item".to_string() } else { format!("{p}_") };
            let t = RustTy::Param(own.clone());
            scope.types.insert(std::mem::replace(p, own), if iterates { RustTy::Iter(t.boxed()) } else { t });
        }
        let of = self.ty(imp.get("for").ok_or("a type is unknown")?, &scope)?;
        match &of {
            RustTy::Named(..) | RustTy::Error | RustTy::Fn(..) | RustTy::Ref(..) | RustTy::Box(_) => return Ok(()),
            RustTy::Slice(t) | RustTy::Iter(t) => {
                scope.associated.extend(["Output", "Item"].map(|n| (n.to_string(), (**t).clone())));
            }
            _ => {}
        }
        scope.self_ty = Some(of.clone());
        let args = self.args(imp.get("trait").ok_or("a trait is unknown")?, &scope)?;
        let own = ids(imp.get("items"));
        let own: Vec<&Json> = own.iter().filter_map(|id| p.docs.item(*id)).collect();
        for item in &own {
            if let ("assoc_type", t) = inner(item) {
                if let Some(t) = t.has("type").and_then(|t| self.ty(t, &scope).ok()) {
                    scope.associated.insert(name(item).into(), t);
                }
            }
        }
        let provided = ids(about.get("items"));
        let provided = provided.iter().filter_map(|id| p.docs.item(*id));
        let provided = provided.filter(|i| !own.iter().any(|o| name(o) == name(i)));
        let mut trait_scope = scope.clone();
        trait_scope.types.extend(type_params(about).into_iter().map(|p| p.0).zip(args.iter().cloned()));
        let all: Vec<(&Json, &Scope)> =
            own.iter().map(|i| (*i, &scope)).chain(provided.map(|i| (i, &trait_scope))).collect();
        for (item, scope) in all {
            let method = name(item);
            if inner(item).0 != "function" || !members.contains(method) {
                continue;
            }
            let version = *self.versions.entry(method.to_string()).or_default();
            let full = format!("Rust.({method}).{version}");
            let path = Path::Method(of.clone(), Some((format!("::{}", p.name), args.clone())), method.into());
            let (mut def, mut f) = match self.signature(item, &full, path, scope) {
                Ok(both) => both,
                Err(why) => {
                    self.refused.insert(format!("({method})"), why);
                    continue;
                }
            };
            if def.receiver.take().is_none() {
                continue;
            }
            // `Unique<Self>` has no name for a list, but it gives items.
            let unnamed = |t: &RustTy| match t {
                RustTy::Named(_, ts) => ts.iter().any(|t| t.any(&|t| matches!(t, RustTy::Iter(_)))),
                RustTy::Ref(_, t) => matches!(**t, RustTy::Iter(_)),
                _ => false,
            };
            if unnamed(&f.ret) {
                let Some(item) = self.items_of(&f.ret) else {
                    self.refused.insert(format!("({method})"), "the type it returns has no name in Nozomi".into());
                    continue;
                };
                f.ret = RustTy::Iter(item.boxed());
                def.ret = Some(written_type(&f.ret));
            }
            if f.params.iter().chain([&f.ret]).any(|t| t.any(&unnamed)) {
                continue;
            }
            def.unit_param = false;
            def.params.insert(0, self.param("self".into(), &f.params[0]));
            add_generics(&mut def, &mut f, &of, &bounds);
            *self.versions.entry(method.to_string()).or_default() += 1;
            self.crates.fns.insert(full, vec![f]);
            self.items.push(Stmt::Fns { rec: false, fns: vec![def] });
        }
        Ok(())
    }

    /// The items of an iterator that a crate declares.
    fn items_of(&mut self, t: &RustTy) -> Option<RustTy> {
        let RustTy::Named(name, args) = t else { return None };
        let (docs, id) = self.homes.get(name)?.clone();
        let data = inner(docs.item(id)?).1;
        for imp in ids(data.get("impls")).into_iter().filter_map(|id| docs.item(id)).map(|i| inner(i).1) {
            let tr = imp.has("trait").and_then(|t| t.get("path")).and_then(Json::str).unwrap_or("");
            if tr.rsplit("::").next() != Some("Iterator") || !is_for_the_type(imp, id) {
                continue;
            }
            let names = type_params(imp).into_iter().map(|p| (p.0.clone(), RustTy::Param(p.0)));
            let mut scope =
                Scope { docs: docs.clone(), self_ty: None, types: names.collect(), associated: HashMap::new() };
            let RustTy::Named(_, params) = self.ty(imp.get("for")?, &scope).ok()? else { return None };
            for (p, t) in params.iter().zip(args) {
                if let RustTy::Param(p) = p {
                    scope.types.insert(p.clone(), t.clone());
                }
            }
            let item =
                ids(imp.get("items")).into_iter().filter_map(|id| docs.item(id)).find(|i| self::name(i) == "Item")?;
            return self.ty(inner(item).1.get("type")?, &scope).ok();
        }
        None
    }

    /// What a `for` over this type gives, if it only has `IntoIterator`.
    fn loops(&mut self, p: &Pending, data: &Json, scope: &Scope) -> Vec<FnDef> {
        let mut out = Vec::new();
        for id in ids(data.get("impls")) {
            let Some(imp) = p.docs.item(id).map(|i| inner(i).1) else { continue };
            let tr = imp.has("trait").and_then(|t| t.get("path")).and_then(Json::str).unwrap_or("");
            if tr.rsplit("::").next() != Some("IntoIterator") || imp.has("blanket_impl").is_some() {
                continue;
            }
            let Some(of) = imp.get("for") else { continue };
            let lent = of.get("borrowed_ref").filter(|r| !r.get("is_mutable").is_some_and(Json::is_true));
            let is_owned = is_for_the_type(imp, p.id);
            if lent.is_none() && !is_owned {
                continue;
            }
            let own = Scope { types: HashMap::new(), ..scope.clone() };
            let Ok(RustTy::Named(_, names)) = self.ty(lent.and_then(|r| r.get("type")).unwrap_or(of), &own) else {
                continue;
            };
            let item = ids(imp.get("items")).into_iter().filter_map(|id| p.docs.item(id)).find(|i| name(i) == "Item");
            let Some(Ok(item)) = item.and_then(|i| inner(i).1.get("type")).map(|t| self.ty(t, &own)) else {
                continue;
            };
            // The impl has its own names for the type's parameters.
            let Some(RustTy::Named(_, params)) = &scope.self_ty else { continue };
            let names = names.iter().zip(params).filter_map(|(n, t)| match n {
                RustTy::Param(n) => Some((n.clone(), t.clone())),
                _ => None,
            });
            let item = item.with(&names.collect());
            let key = if is_owned { ITEM } else { LENT_ITEM };
            let of = scope.self_ty.clone().expect("checked just now");
            let (mut def, f) = self.value(key, Path::Method(of, None, key.into()), item);
            (def.receiver, def.unit_param) = (Some(Receiver::Value), false);
            self.crates.fns.insert(format!("{}.{key}", p.name), vec![f]);
            out.push(def);
        }
        out
    }

    fn param(&self, name: String, t: &RustTy) -> Param {
        let pat = Pat { kind: PatKind::Bind { name, mutable: false }, span: self.span.clone() };
        Param { pat, label: None, default: None, ty: Some(written_type(t)) }
    }

    // ------------------------------------------------------------- operators

    /// The operators of the types so far, those of a number with one of them
    /// included: `2.0 * v`.
    fn operators(&mut self, members: &HashSet<String>) {
        let mut crates: Vec<Rc<Docs>> = self.docs.values().cloned().collect();
        crates.sort_by(|a, b| a.name.cmp(&b.name));
        for docs in crates {
            for (id, key) in docs.operators.clone() {
                let Some(imp) = docs.item(id).map(|i| inner(i).1).filter(|_| members.contains(key)) else { continue };
                let right = imp.has("trait").and_then(|t| t.has("args")?.get("angle_bracketed")?.get("args"));
                let right = right.and_then(|a| a.items().first()?.get("type"));
                let known = |t: &Json| {
                    let t = t.get("borrowed_ref").and_then(|t| t.get("type")).unwrap_or(t);
                    let id = t.get("resolved_path").and_then(|p| p.get("id")).and_then(super::docs::id);
                    id.and_then(|id| docs.declared(id)).is_some_and(|d| self.names.contains_key(&d.path))
                };
                let Some(left) = imp.get("for") else { continue };
                let wanted = known(left) || left.get("primitive").is_some() && right.is_some_and(known);
                if wanted && self.operators.insert((docs.name.clone(), id)) {
                    // One that can't be used is as good as none.
                    let _ = self.operator(&docs, imp, key);
                }
            }
        }
    }

    fn operator(&mut self, docs: &Rc<Docs>, imp: &Json, key: &'static str) -> Result<(), Refused> {
        let mut scope = Scope { docs: docs.clone(), self_ty: None, types: HashMap::new(), associated: HashMap::new() };
        let bounds = bounds_of(imp);
        for (p, _) in &bounds {
            scope.types.insert(p.clone(), RustTy::Param(p.clone()));
        }
        for (p, bounds) in &bounds {
            if let Some(t) = self.from_bounds(bounds, &scope)? {
                scope.types.insert(p.clone(), t);
            }
        }
        let left = self.ty(imp.get("for").ok_or("a type is unknown")?, &scope)?;
        scope.self_ty = Some(left.clone());
        let tr = imp.get("trait").ok_or("a trait is unknown")?;
        let args = self.args(tr, &scope)?;
        let of = OPERATORS.iter().find(|o| o.1 == key).map_or("", |o| o.0);
        let items = ids(imp.get("items"));
        let items: Vec<&Json> = items.iter().filter_map(|id| docs.item(*id)).collect();
        for item in &items {
            if let ("assoc_type", t) = inner(item) {
                scope.associated.insert(name(item).into(), self.ty(t.get("type").ok_or("a type is unknown")?, &scope)?);
            }
        }
        // `IndexMut` returns the `Output` of `Index`.
        if key == INDEX_MUT {
            let index = docs.operators.iter().filter(|o| o.1 == INDEX).filter_map(|o| docs.item(o.0));
            for other in index.map(|i| inner(i).1).filter(|i| i.get("for") == imp.get("for")) {
                let same = |i: &Json| i.get("trait").and_then(|t| t.get("args")).cloned();
                let own = ids(other.get("items")).into_iter().filter_map(|id| docs.item(id));
                for item in own.filter(|_| same(other) == same(imp)) {
                    if let ("assoc_type", t) = inner(item) {
                        let t = self.ty(t.get("type").ok_or("a type is unknown")?, &scope)?;
                        scope.associated.insert(name(item).into(), t);
                    }
                }
            }
        }
        let item = items.iter().find(|i| inner(i).0 == "function").ok_or("it has no function")?;
        let version = *self.versions.entry(key.into()).or_default();
        let full = format!("Rust.{key}.{version}");
        let path = Path::Method(left.clone(), Some((format!("::std::ops::{of}"), args)), name(item).into());
        let (mut def, mut f) = self.signature(item, &full, path, &scope)?;
        // An ordinary function: the value on the left is its first parameter.
        def.receiver = None;
        def.params.insert(0, self.param("left".into(), &f.params[0]));
        add_generics(&mut def, &mut f, &left, &bounds);
        *self.versions.entry(key.into()).or_default() += 1;
        self.crates.fns.insert(full, vec![f]);
        self.items.push(Stmt::Fns { rec: false, fns: vec![def] });
        Ok(())
    }

    // ------------------------------------------------------------- structs and enums

    fn define(&mut self, p: &Pending, members: &HashSet<String>) {
        let Some(item) = p.docs.item(p.id) else { return };
        let (kind, data) = inner(item);
        let generics: Vec<String> = type_params(data).into_iter().filter(|g| !g.1).map(|g| g.0).collect();
        let self_ty = RustTy::Named(p.name.clone(), generics.iter().map(|g| RustTy::Param(g.clone())).collect());
        let scope = Scope {
            docs: p.docs.clone(),
            self_ty: Some(self_ty.clone()),
            types: generics.iter().map(|g| (g.clone(), RustTy::Param(g.clone()))).collect(),
            associated: HashMap::new(),
        };
        let mut fields = HashMap::new();
        let mut field = |s: &mut Self, scope: &Scope, id: Id, key: String| -> Option<(String, Type)> {
            let item = p.docs.item(id)?;
            let t = s.ty(inner(item).1, scope).ok()?;
            let written = written_type(&t);
            fields.insert(key, t);
            Some((name(item).to_string(), written))
        };
        let mut partial = HashSet::new();
        let deriving = self.traits(p, data);
        if kind == "struct" {
            let mut shown: Vec<(String, Type)> = Vec::new();
            let mut show = |s: &mut Self, scope: &Scope, data: &Json| {
                let kind = data.get("kind");
                let plain = kind.and_then(|k| k.get("plain"));
                let all = plain.and_then(|k| k.get("fields")).or(kind.and_then(|k| k.get("tuple")));
                let mut whole = !plain.is_some_and(has_hidden);
                for id in all.map(|a| a.items()).unwrap_or_default().iter().map(super::docs::id) {
                    let item = id.and_then(|id| p.docs.item(id));
                    let Some((id, n)) = id.zip(item.map(|i| name(i).to_string())) else {
                        whole = false;
                        continue;
                    };
                    if !shown.iter().any(|f| f.0 == n) {
                        let found = field(s, scope, id, n);
                        whole &= found.is_some();
                        shown.extend(found);
                    }
                }
                whole
            };
            if !show(self, &scope, data) || is_non_exhaustive(item) {
                partial.insert(String::new());
            }
            // The `x` of a `Vec4` is a field of a private type behind it.
            if let Some(target) = self.private_target(p, data, &scope) {
                show(self, &target.0, target.1);
            }
            self.items.push(Stmt::Struct(StructDef {
                name: p.name.clone(),
                generics: generics.clone(),
                fields: shown,
                deriving,
                attributes: vec![],
                span: self.span.clone(),
            }));
        } else {
            let mut variants = Vec::new();
            let listed = ids(data.get("variants"));
            let mut hidden = is_non_exhaustive(item) || data.get("has_stripped_variants").is_some_and(Json::is_true);
            for id in listed {
                let Some(v) = p.docs.item(id) else { continue };
                let shape = inner(v).1.get("kind");
                let n = name(v).to_string();
                let payload = match shape.and_then(Json::only) {
                    None => Some(VariantPayload::None),
                    Some(("tuple", parts)) => {
                        let parts = parts.items().iter().enumerate();
                        let types: Option<Vec<Type>> = parts
                            .map(|(i, part)| Some(field(self, &scope, super::docs::id(part)?, format!("{n}.{i}"))?.1))
                            .collect();
                        types.map(VariantPayload::Tuple)
                    }
                    Some((_, data)) => {
                        let mut whole = !has_hidden(data) && !is_non_exhaustive(v);
                        let mut fields = Vec::new();
                        for id in ids(data.get("fields")) {
                            let named = p.docs.item(id).map(|f| format!("{n}.{}", name(f)));
                            let found = named.and_then(|key| field(self, &scope, id, key));
                            whole &= found.is_some();
                            fields.extend(found);
                        }
                        if !whole {
                            partial.insert(n.clone());
                        }
                        Some(VariantPayload::Record(fields))
                    }
                };
                match payload {
                    Some(payload) => variants.push(VariantDef { name: n, payload, from: false }),
                    None => hidden = true,
                }
            }
            if hidden {
                // Never matched by name, so a `match` needs a `_` arm.
                variants.push(VariantDef { name: "_".into(), payload: VariantPayload::None, from: false });
            }
            self.items.push(Stmt::Enum(EnumDef {
                name: p.name.clone(),
                generics: generics.clone(),
                variants,
                deriving,
                span: self.span.clone(),
            }));
        }
        if let Some(t) = self.crates.types.get_mut(&p.name) {
            t.lifetimes = lifetimes(data);
            t.fields = fields;
            t.partial = partial;
        }
        self.methods(p, data, &scope, members);
        let loops = self.loops(p, data, &scope);
        if !loops.is_empty() {
            self.items.push(Stmt::Impl(ImplDef {
                trait_name: None,
                ty: written_type(&self_ty),
                bounds: generics.into_iter().map(|param| Bound { param, traits: vec![] }).collect(),
                items: vec![Stmt::Fns { rec: false, fns: loops }],
                span: self.span.clone(),
            }));
        }
    }

    /// The type a `Deref` leads to, if the program can't name it.
    fn private_target<'d>(&mut self, p: &'d Pending, data: &Json, scope: &Scope) -> Option<(Scope, &'d Json)> {
        for id in ids(data.get("impls")) {
            let Some(imp) = p.docs.item(id).map(|i| inner(i).1) else { continue };
            let Some(tr) = imp.has("trait").and_then(|t| t.get("path")).and_then(Json::str) else { continue };
            if tr.rsplit("::").next() != Some("Deref") || !is_for_the_type(imp, p.id) {
                continue;
            }
            let target = ids(imp.get("items")).into_iter().find_map(|id| match inner(p.docs.item(id)?) {
                ("assoc_type", t) => t.get("type"),
                _ => None,
            })?;
            let path = target.get("resolved_path")?;
            if self.ty(target, scope).is_ok() {
                return None;
            }
            let (_, about) = inner(p.docs.item(path.get("id").and_then(super::docs::id)?)?);
            let args = self.args(path, scope).ok()?;
            let types = type_params(about).into_iter().map(|p| p.0).zip(args).collect();
            return Some((Scope { types, ..scope.clone() }, about));
        }
        None
    }

    /// The Nozomi traits a type has.
    fn traits(&mut self, p: &Pending, data: &Json) -> Vec<String> {
        let mut out = Vec::new();
        for id in ids(data.get("impls")) {
            let Some(imp) = p.docs.item(id).map(|i| inner(i).1) else { continue };
            if imp.has("blanket_impl").is_some() || !is_for_the_type(imp, p.id) {
                continue;
            }
            let Some(tr) = imp.has("trait").and_then(|t| t.get("path")).and_then(Json::str) else { continue };
            let short = tr.rsplit("::").next().unwrap_or(tr);
            let ty = self.crates.types.get_mut(&p.name).expect("defined types are listed");
            match short {
                "Clone" => ty.clone = true,
                "Display" => ty.display = true,
                _ => {}
            }
            let nozomi = match short {
                "PartialEq" => "Eq",
                "Copy" | "Clone" | "Ord" | "Hash" | "Display" => short,
                _ => continue,
            };
            if !out.iter().any(|o| o == nozomi) {
                out.push(nozomi.to_string());
            }
        }
        out
    }

    fn methods(&mut self, p: &Pending, data: &Json, scope: &Scope, members: &HashSet<String>) {
        let wanted = |n: &str| members.contains(n) || matches!(n, "next" | "deref" | "deref_mut");
        // The methods of the type itself come before those of traits.
        let mut taken: HashMap<String, Option<Id>> = HashMap::new();
        for inherent in [true, false] {
            for id in ids(data.get("impls")) {
                let Some(imp) = p.docs.item(id).map(|i| inner(i).1) else { continue };
                let tr = imp.has("trait");
                let flag = |key: &str| imp.get(key).is_some_and(Json::is_true);
                if tr.is_none() != inherent || flag("is_synthetic") || flag("is_negative") {
                    continue;
                }
                let own = ids(imp.get("items"));
                let own: Vec<&Json> = own.iter().filter_map(|id| p.docs.item(*id)).collect();
                let provided = imp.get("provided_trait_methods").map(|m| m.items()).unwrap_or_default();
                let mut names = own.iter().map(|i| name(i)).chain(provided.iter().filter_map(Json::str));
                if !names.any(wanted) {
                    continue;
                }
                let blanket = imp.has("blanket_impl").is_some();
                if !blanket && !is_for_the_type(imp, p.id) {
                    continue;
                }
                let trait_id = tr.and_then(|t| t.get("id")).and_then(super::docs::id);
                let _ = self.impl_methods(p, imp, trait_id, blanket, &own, scope, &wanted, &mut taken);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn impl_methods(
        &mut self,
        p: &Pending,
        imp: &Json,
        trait_id: Option<Id>,
        blanket: bool,
        own: &[&Json],
        scope: &Scope,
        wanted: &impl Fn(&str) -> bool,
        taken: &mut HashMap<String, Option<Id>>,
    ) -> Result<(), Refused> {
        let self_ty = scope.self_ty.clone().unwrap_or(RustTy::Unit);
        let mut scope = Scope { types: HashMap::new(), ..scope.clone() };
        let mut params: Vec<String> = type_params(imp).into_iter().map(|p| p.0).collect();
        if blanket {
            // `impl<R: RngCore> Rng for R`: `R` is this type.
            let Some(of) = imp.has("blanket_impl").and_then(|b| b.get("generic")).and_then(Json::str) else {
                return Ok(());
            };
            scope.types.insert(of.into(), self_ty.clone());
            params = match &self_ty {
                RustTy::Named(_, args) => {
                    args.iter().filter_map(|a| if let RustTy::Param(p) = a { Some(p.clone()) } else { None }).collect()
                }
                _ => vec![],
            };
        } else {
            // `impl Table<u8>` is about one kind of table.
            scope.self_ty = Some(self.ty(imp.get("for").ok_or("a type is unknown")?, &scope)?);
        }
        let of = scope.self_ty.clone().unwrap_or(RustTy::Unit);
        let mut from_trait = None;
        let mut trait_docs = None;
        if let Some(id) = trait_id {
            let declared = p.docs.declared(id).ok_or("a trait is unknown")?;
            let short = declared.path.last().map(|s| s.as_str()).unwrap_or("");
            let std = STD.contains(&declared.path[0].as_str());
            // Operators are written as such.
            let is_operator = OPERATORS.iter().any(|o| o.0 == short);
            if std && (blanket || is_operator || OWN_WAY.contains(&short)) {
                return Ok(());
            }
            let public = if std {
                // `core::str::traits::FromStr` is `std::str::FromStr`.
                Some(format!("std::{}::{short}", declared.path[1]))
            } else {
                p.docs.public(id).map(String::from).or_else(|| self.public_elsewhere(&declared.path))
            };
            let public = public.ok_or("its trait can't be named")?;
            let tr = imp.get("trait").ok_or("a trait is unknown")?;
            let args = self.args(tr, &scope)?;
            if !std {
                let origin = if declared.own { p.docs.clone() } else { self.docs(&declared.path[0])? };
                let own_id = if declared.own { Some(id) } else { origin.find(&declared.path) };
                if let Some(own_id) = own_id {
                    trait_docs = Some((origin, own_id));
                }
            }
            from_trait = Some((format!("::{public}"), args));
        }
        for item in own {
            if let ("assoc_type", t) = inner(item) {
                if let Some(t) = t.has("type").and_then(|t| self.ty(t, &scope).ok()) {
                    scope.associated.insert(name(item).into(), t);
                }
            }
        }
        let mut found: Vec<(&Json, Scope)> = own.iter().map(|i| (*i, scope.clone())).collect();
        if let Some((docs, id)) = &trait_docs {
            let Some(item) = docs.item(*id) else { return Ok(()) };
            let (_, about) = inner(item);
            let mut scope = Scope { docs: docs.clone(), types: HashMap::new(), ..scope };
            if let Some((_, args)) = &from_trait {
                scope.types = type_params(about).into_iter().map(|p| p.0).zip(args.iter().cloned()).collect();
            }
            for id in ids(about.get("items")) {
                let Some(item) = docs.item(id) else { continue };
                if !own.iter().any(|o| name(o) == name(item)) {
                    found.push((item, scope.clone()));
                }
            }
        }
        let mut fns = Vec::new();
        for (item, scope) in found {
            let n = name(item).to_string();
            let (kind, data) = inner(item);
            if !matches!(kind, "function" | "assoc_const") || !wanted(&n) {
                continue;
            }
            let full = format!("{}.{n}", p.name);
            // `From` can be there once for each type it converts from.
            let again = match taken.get(&n) {
                None => false,
                Some(earlier) if trait_id.is_some() && *earlier == trait_id => true,
                Some(_) => continue,
            };
            let path = Path::Method(of.clone(), from_trait.clone(), n.clone());
            let made = match data.get("type").filter(|_| kind == "assoc_const") {
                Some(t) => self.ty(t, &scope).map(|t| self.value(&n, path, t)),
                None => self.signature(item, &n, path, &scope),
            };
            let (mut def, f) = match made {
                Ok(x) => x,
                Err(why) => {
                    self.refused.entry(full).or_insert(why);
                    continue;
                }
            };
            let one_of_many = trait_id.is_some() && def.receiver.is_none() && def.params.len() == 1;
            if again {
                if one_of_many {
                    self.crates.fns.get_mut(&full).map(|fs| fs.push(f));
                }
                continue;
            }
            if one_of_many && from_trait.as_ref().is_some_and(|t| !t.1.is_empty()) {
                // The argument says which one is meant.
                def.generics.push("From".into());
                def.params = vec![self.param("from".into(), &RustTy::Param("From".into()))];
            }
            taken.insert(n, trait_id);
            self.refused.remove(&full);
            self.crates.fns.insert(full, vec![f]);
            fns.push(def);
        }
        if fns.is_empty() {
            return Ok(());
        }
        self.items.push(Stmt::Impl(ImplDef {
            trait_name: None,
            ty: written_type(&of),
            bounds: params.into_iter().map(|param| Bound { param, traits: vec![] }).collect(),
            items: vec![Stmt::Fns { rec: false, fns }],
            span: self.span.clone(),
        }));
        Ok(())
    }

    /// The public path of another crate's item, if the program lists it.
    fn public_elsewhere(&mut self, declared: &[String]) -> Option<String> {
        if !self.lists(&declared[0]) {
            return None;
        }
        let docs = self.docs(&declared[0]).ok()?;
        docs.find(declared).and_then(|id| docs.public(id)).map(String::from)
    }
}

/// The type parameters of an impl belong to each function made from it.
fn add_generics(def: &mut FnDef, f: &mut RustFn, of: &RustTy, bounds: &[(String, Vec<&Json>)]) {
    for (p, bounds) in bounds {
        if !f.params.iter().any(|t| t.mentions(p)) {
            continue;
        }
        def.generics.push(p.clone());
        // One in the type itself is what the value has: `String`.
        if !of.any(&|t| matches!(t, RustTy::Named(..)) && t.mentions(p)) {
            let text = text_as(bounds, f.ret.mentions(p));
            f.generics.push(Generic { name: p.clone(), text, is_free: bounds.is_empty(), function: None });
        }
    }
}

/// The type parameters of an item that a call works out, with their bounds.
fn bounds_of(data: &Json) -> Vec<(String, Vec<&Json>)> {
    let all = data.get("generics");
    let list = |key: &str| all.and_then(|g| g.get(key)).map(|p| p.items()).unwrap_or_default();
    let mut out = Vec::new();
    for p in list("params") {
        let Some(("type", about)) = p.get("kind").and_then(Json::only) else { continue };
        if about.get("is_synthetic").is_some_and(Json::is_true) {
            continue;
        }
        let own = name(p);
        let mut bounds: Vec<&Json> = about.get("bounds").map(|b| b.items()).unwrap_or_default().iter().collect();
        for w in list("where_predicates").iter().filter_map(|w| w.get("bound_predicate")) {
            if w.get("type").and_then(|t| t.get("generic")).and_then(Json::str) == Some(own) {
                bounds.extend(w.get("bounds").map(|b| b.items()).unwrap_or_default());
            }
        }
        out.push((own.to_string(), bounds));
    }
    out
}

fn owned_generic(name: String) -> Generic {
    Generic { name, text: TextAs::Owned, is_free: false, function: None }
}

/// What is around the `dyn Trait` of a parameter, and how text is passed for it.
fn dyn_param(t: &Json) -> Option<(fn(Box<RustTy>) -> RustTy, TextAs)> {
    let is_dyn = |t: &Json| t.get("dyn_trait").is_some();
    if let Some(r) = t.get("borrowed_ref") {
        let mutable = r.get("is_mutable").is_some_and(Json::is_true);
        let around: fn(_) -> _ = if mutable { |t| RustTy::Ref(true, t) } else { |t| RustTy::Ref(false, t) };
        return r.get("type").is_some_and(is_dyn).then_some((around, TextAs::Borrowed));
    }
    let path = t.get("resolved_path")?;
    let args = path.get("args")?.get("angle_bracketed")?.get("args")?;
    let boxed = path.get("path")?.str()?.ends_with("Box") && args.items().first()?.get("type").is_some_and(is_dyn);
    boxed.then_some((RustTy::Box, TextAs::Owned))
}

/// How text is passed for a type parameter with these bounds.
fn text_as(bounds: &[&Json], in_result: bool) -> TextAs {
    let forever = bounds.iter().any(|b| b.get("outlives").and_then(Json::str) == Some("'static"));
    let modifier =
        |b: &&Json| b.get("trait_bound").and_then(|b| b.get("modifier")).and_then(Json::str) == Some("maybe");
    if bounds.iter().any(modifier) {
        TextAs::Unsized
    } else if forever || in_result {
        TextAs::Owned
    } else {
        TextAs::Borrowed
    }
}

/// The type parameters of an item, and whether each has a default.
fn type_params(data: &Json) -> Vec<(String, bool)> {
    let params = data.get("generics").and_then(|g| g.get("params")).map(|p| p.items()).unwrap_or_default();
    params
        .iter()
        .filter_map(|p| {
            let kind = p.get("kind")?.get("type")?;
            Some((name(p).to_string(), kind.has("default").is_some()))
        })
        .collect()
}
fn lifetimes(data: &Json) -> usize {
    let params = data.get("generics").and_then(|g| g.get("params")).map(|p| p.items()).unwrap_or_default();
    params.iter().filter(|p| p.get("kind").is_some_and(|k| k.get("lifetime").is_some())).count()
}

/// Is this `impl … for Type`, and not `for &Type`?
fn is_for_the_type(imp: &Json, ty: Id) -> bool {
    imp.get("for").and_then(|f| f.get("resolved_path")).and_then(|p| p.get("id")).and_then(id) == Some(ty)
}

/// Does it have fields that only its crate can see?
fn has_hidden(fields: &Json) -> bool {
    fields.get("has_stripped_fields").is_some_and(Json::is_true)
}

fn is_non_exhaustive(item: &Json) -> bool {
    let attributes = item.get("attrs").map(|a| a.items()).unwrap_or_default();
    attributes.iter().any(|a| a.str() == Some("non_exhaustive"))
}

fn bound(b: &Json) -> Option<Bounded<'_>> {
    // Those of a `dyn` have no more around them.
    let tr = b.get("trait_bound").unwrap_or(b).get("trait")?;
    let path = tr.get("path")?.str()?;
    let trait_ = path.rsplit("::").next().unwrap_or(path).to_string();
    Some(Bounded { trait_, id: tr.get("id").and_then(id), args: tr.has("args") })
}

/// Do only ranges have this trait? Then a parameter with it is a range.
fn only_ranges(docs: &Docs, id: Id) -> bool {
    let Some(item) = docs.item(id) else { return false };
    let implementations = ids(inner(item).1.get("implementations"));
    !implementations.is_empty()
        && implementations.iter().all(|i| {
            let of = docs.item(*i).and_then(|i| inner(i).1.get("for")?.get("resolved_path")?.get("path")?.str());
            of.is_some_and(|p| p.rsplit("::").next().unwrap_or(p).starts_with("Range"))
        })
}

/// A Rust type as the checker sees it: borrows and boxes don't show.
fn written_type(t: &RustTy) -> Type {
    let path = |name: &str, args: Vec<Type>| Type::Path { segments: vec![name.to_string()], args };
    match t {
        RustTy::Unit => Type::Tuple(vec![]),
        RustTy::Prim(p) | RustTy::Param(p) => path(p, vec![]),
        RustTy::Wide(p) => path(narrow(p), vec![]),
        RustTy::Text(_) => path("String", vec![]),
        RustTy::Vec(t) | RustTy::Slice(t) | RustTy::Array(t, _) | RustTy::Iter(t) => {
            path("Vector", vec![written_type(t)])
        }
        RustTy::Option(t) => Type::Option(Box::new(written_type(t))),
        RustTy::Result(a, b) => path("Result", vec![written_type(a), written_type(b)]),
        RustTy::Tuple(ts) => Type::Tuple(ts.iter().map(written_type).collect()),
        RustTy::Box(t) => written_type(t),
        RustTy::Ref(mutable, t) => Type::Ref { mutable: *mutable, inner: Box::new(written_type(t)) },
        RustTy::Map(k, v) => path("Map", vec![written_type(k), written_type(v)]),
        RustTy::Range(t) | RustTy::AnyRange(t) => path("Range", vec![written_type(t)]),
        RustTy::Fn(ps, r) if ps.is_empty() => {
            Type::Fn { params: vec![Type::Tuple(vec![])], ret: Box::new(written_type(r)) }
        }
        RustTy::Fn(ps, r) => Type::Fn { params: ps.iter().map(written_type).collect(), ret: Box::new(written_type(r)) },
        RustTy::Error => path("Error", vec![]),
        RustTy::Named(n, args) => path(n, args.iter().map(written_type).collect()),
        RustTy::Core(_) => Type::Infer,
    }
}
