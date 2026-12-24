//! Modules: every file a program uses, joined into one `File`.
//!
//! `mod Order` in `main.nz` is the file `order.nz` next to it, and
//! `mod Pricing` in `order.nz` is `order/pricing.nz`. Each item of a module
//! gets its full name, `Order.ship`, and each use of it is rewritten to that
//! name, so the checker and the backends see one flat program. Items of the
//! main file keep their short names.
//!
//! The standard library's Nozomi files are built into the compiler. A
//! program that doesn't use one doesn't pay for it.
//!
//! All the files' text is joined too: a `Span` is a range in the whole, and
//! `Sources::locate` turns it back into a file and a place in it.

use crate::ast::*;
use crate::check::CheckError;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The standard library. Modules marked `true` need no `use` (D271).
const STD: &[(&str, bool, &str)] = &[
    ("Set", true, include_str!("../../../std/set.nz")),
    ("Json", true, include_str!("../../../std/json.nz")),
    ("Math", true, include_str!("../../../std/math.nz")),
    ("Random", true, include_str!("../../../std/random.nz")),
    ("Deque", false, include_str!("../../../std/deque.nz")),
    ("Heap", false, include_str!("../../../std/heap.nz")),
];
/// Methods the standard library adds to the built-in types. A file is read
/// when the program uses the name of one of its methods.
const STD_METHODS: &[(&str, &str)] = &[
    ("Vector", include_str!("../../../std/vector.nz")),
    ("String", include_str!("../../../std/string.nz")),
    ("Map", include_str!("../../../std/map.nz")),
    ("Option", include_str!("../../../std/option.nz")),
];

pub struct Source {
    pub path: String,
    start: usize,
    end: usize,
}

/// The text of every file.
#[derive(Default)]
pub struct Sources {
    text: String,
    files: Vec<Source>,
}

impl Sources {
    fn add(&mut self, path: String, text: &str) -> usize {
        let start = self.text.len();
        self.text.push_str(text);
        self.files.push(Source { path, start, end: self.text.len() });
        // So that the end of one file isn't the start of the next.
        self.text.push('\n');
        start
    }
    fn file(&self, offset: usize) -> &Source {
        self.files.iter().rev().find(|f| f.start <= offset).unwrap_or(&self.files[0])
    }
    /// The file a span is in, its text, and the span in that text.
    pub fn locate(&self, span: &Span) -> (&str, &str, Span) {
        let f = self.file(span.start);
        let end = span.end.clamp(span.start, f.end.max(span.start));
        (&f.path, &self.text[f.start..f.end], span.start - f.start..end - f.start)
    }
    /// `order.nz:3:5`
    pub fn place(&self, span: &Span) -> String {
        let (path, text, at) = self.locate(span);
        let (line, col) = crate::line_col(text, at.start);
        format!("{path}:{line}:{col}")
    }
}

/// A program: its items, and the text they came from.
pub struct Linked {
    pub file: File,
    pub sources: Sources,
    pub errors: Vec<CheckError>,
}

/// Read a program that starts at the file `path`.
pub fn link(path: &str, source: &str) -> Linked {
    let mut l = Linker::default();
    let dir = Path::new(path).parent().unwrap_or(Path::new("")).to_path_buf();
    let main = l.add("", path.to_string(), source, dir, false);
    l.load_mods(main);
    // Resolving a name can bring in a library module, so the list grows.
    let mut i = 0;
    while i < l.modules.len() {
        l.resolve_module(i);
        i += 1;
        if i == l.modules.len() {
            l.add_std_methods();
        }
    }
    // A module's constants come before the main file, which may use them.
    let mut items = Vec::new();
    for m in l.modules.iter_mut().skip(1) {
        items.append(&mut m.items);
    }
    items.append(&mut l.modules[main].items);
    l.errors.sort_by_key(|e| e.span.start);
    Linked { file: File { items }, sources: l.sources, errors: l.errors }
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Value,
    Struct,
    Type,
}

struct Module {
    /// `Order.Pricing`; empty for the main file.
    name: String,
    std: bool,
    /// Where its own `mod` files are.
    dir: PathBuf,
    items: Vec<Stmt>,
    /// What it declares, by short name.
    declared: HashMap<String, Item>,
    mods: HashMap<String, usize>,
}

impl Module {
    fn full(&self, name: &str) -> String {
        // The library's `Set` is the type in its module `Set`.
        let is_the_type = self.std && short_name(&self.name) == name;
        if self.name.is_empty() { name.to_string() } else if is_the_type { self.name.clone() } else { format!("{}.{name}", self.name) }
    }
}

/// What a name or a path means.
#[derive(Clone, PartialEq)]
enum Target {
    Item(String, Item),
    Module(usize),
}

#[derive(Default)]
struct Linker {
    sources: Sources,
    modules: Vec<Module>,
    errors: Vec<CheckError>,
    loaded_std: HashMap<&'static str, usize>,
    loaded_methods: HashSet<&'static str>,
    /// Every `x.name` in the program.
    members: HashSet<String>,
    // The module being resolved:
    at: usize,
    uses: HashMap<String, Target>,
    locals: Vec<HashSet<String>>,
}

impl Linker {
    fn error(&mut self, code: &'static str, span: &Span, message: String, help: Option<String>) {
        if !self.errors.iter().any(|e| e.span == *span) {
            self.errors.push(CheckError { code, message, span: span.clone(), label: None, notes: vec![], help });
        }
    }

    fn add(&mut self, name: &str, path: String, text: &str, dir: PathBuf, std: bool) -> usize {
        let start = self.sources.add(path, text);
        let (file, errors) = crate::parse::parse_part(&self.sources.text[..start + text.len()], start);
        for e in errors {
            self.errors.push(CheckError { code: "syntax", message: e.message, span: e.span, label: None, notes: vec![], help: None });
        }
        let mut declared = HashMap::new();
        for item in &file.items {
            match item {
                Stmt::Fns { fns, .. } => fns.iter().for_each(|f| drop(declared.insert(f.name.clone(), Item::Value))),
                Stmt::Const { name, .. } => drop(declared.insert(name.clone(), Item::Value)),
                Stmt::Struct(s) => drop(declared.insert(s.name.clone(), Item::Struct)),
                Stmt::Enum(e) => drop(declared.insert(e.name.clone(), Item::Type)),
                Stmt::Trait(t) => drop(declared.insert(t.name.clone(), Item::Type)),
                _ => {}
            }
        }
        self.modules.push(Module { name: name.to_string(), std, dir, items: file.items, declared, mods: HashMap::new() });
        self.modules.len() - 1
    }

    /// Read the files of the module's `mod` lines, and of theirs.
    fn load_mods(&mut self, at: usize) {
        let mods: Vec<(String, Span)> = self.modules[at].items.iter().filter_map(|s| if let Stmt::Mod { name, span } = s { Some((name.clone(), span.clone())) } else { None }).collect();
        for (name, span) in mods {
            let file = snake(&name);
            let path = self.modules[at].dir.join(format!("{file}.nz"));
            if self.modules[at].declared.contains_key(&name) || self.modules[at].mods.contains_key(&name) {
                self.error("duplicate-name", &span, format!("`{name}` is declared twice in this file"), None);
                continue;
            }
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    let missing = e.kind() == std::io::ErrorKind::NotFound;
                    let message = if missing { format!("there is no file `{}` for the module `{name}`", path.display()) } else { format!("cannot read `{}`: {e}", path.display()) };
                    self.error("missing-module", &span, message, None);
                    continue;
                }
            };
            if path.with_extension("nzi").exists() {
                self.error("unsupported", &span, format!("`{file}.nzi` exists, but interface files can't be checked yet"), Some("remove it for now: a module without one shows everything it has to its package".into()));
            }
            let full = self.modules[at].full(&name);
            let dir = self.modules[at].dir.join(&file);
            let m = self.add(&full, path.to_string_lossy().into_owned(), &text, dir, false);
            self.modules[at].mods.insert(name, m);
            self.load_mods(m);
        }
    }

    fn std(&mut self, name: &str) -> Option<usize> {
        let (name, _, text) = STD.iter().find(|s| s.0 == name)?;
        if let Some(m) = self.loaded_std.get(name) {
            return Some(*m);
        }
        // Its items are `Json.parse`, unless the program has a `Json` too.
        let taken = self.modules.iter().any(|m| m.name == *name) || self.modules[0].declared.contains_key(*name);
        let full = if taken { format!("Nozomi.{name}") } else { name.to_string() };
        let m = self.add(&full, format!("std/{}.nz", snake(name)), text, PathBuf::new(), true);
        self.loaded_std.insert(name, m);
        Some(m)
    }
    /// A library module named like its one type stands for the type: `Set`.
    /// DESIGN-Q: should a program's own modules do this too?
    fn std_target(&self, m: usize, name: &str) -> Target {
        match self.modules[m].declared.get(name) {
            Some(item) => Target::Item(self.modules[m].full(name), *item),
            None => Target::Module(m),
        }
    }

    fn add_std_methods(&mut self) {
        for (name, text) in STD_METHODS {
            if self.loaded_methods.contains(name) {
                continue;
            }
            let wanted = crate::parse::parse_file(text).0.items.iter().any(|s| match s {
                Stmt::Impl(i) => i.items.iter().any(|s| matches!(s, Stmt::Fns { fns, .. } if fns.iter().any(|f| self.members.contains(&f.name)))),
                _ => false,
            });
            if wanted {
                self.loaded_methods.insert(name);
                self.add(&format!("Nozomi.{name}"), format!("std/{}.nz", snake(name)), text, PathBuf::new(), true);
            }
        }
    }

    // ------------------------------------------------------------- names

    /// `name` inside module `m`.
    fn inside(&self, m: usize, name: &str) -> Option<Target> {
        let module = &self.modules[m];
        if let Some(item) = module.declared.get(name) {
            return Some(Target::Item(module.full(name), *item));
        }
        module.mods.get(name).map(|m| Target::Module(*m))
    }

    fn global(&mut self, name: &str) -> Option<Target> {
        if let Some(t) = self.inside(self.at, name) {
            return Some(t);
        }
        if let Some(t) = self.uses.get(name) {
            return Some(t.clone());
        }
        if STD.iter().any(|s| s.0 == name && s.1) {
            let m = self.std(name)?;
            return Some(self.std_target(m, name));
        }
        None
    }
    fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|s| s.contains(name))
    }

    /// The module or item a dotted path means, and how many names of the
    /// path that took: 2 of the 3 in `Order.Status.Shipped`.
    fn path(&mut self, names: &[&str], span: &Span) -> Option<(Target, usize)> {
        let Some(mut t) = self.global(names[0]) else {
            self.suggest(names[0], span);
            return None;
        };
        let mut used = 1;
        while let Target::Module(m) = t {
            let Some(next) = names.get(used) else { break };
            let Some(found) = self.inside(m, next) else {
                let module = self.modules[m].name.clone();
                let near = self.modules[m].declared.keys().find(|d| d.eq_ignore_ascii_case(next) || d.starts_with(next) || next.starts_with(d.as_str())).cloned();
                self.error("unknown-name", span, format!("the module `{module}` has no `{next}`"), near.map(|n| format!("did you mean `{n}`?")));
                return None;
            };
            t = found;
            used += 1;
        }
        Some((t, used))
    }

    /// An unknown name that is a module somewhere: say how to reach it.
    fn suggest(&mut self, name: &str, span: &Span) {
        if STD.iter().any(|s| s.0 == name) {
            self.error("unknown-name", span, format!("`{name}` is not defined"), Some(format!("it is in the standard library: add `use Nozomi.{name}`")));
        } else if let Some(m) = self.modules.iter().find(|m| !m.std && !m.name.is_empty() && m.name.rsplit('.').next() == Some(name)) {
            let help = format!("add `use Crate.{}`", m.name);
            self.error("unknown-name", span, format!("`{name}` is not defined"), Some(help));
        }
    }

    fn use_line(&mut self, path: &[String], span: &Span) {
        let bad = |l: &mut Self, message: String, help: &str| l.error("unknown-name", span, message, Some(help.to_string()));
        let Some(last) = path.last().filter(|_| path.len() > 1) else {
            return bad(self, "a `use` path starts at `Crate`, `Nozomi` or `Rust`".into(), "write `use Crate.Order` for the module in `order.nz`");
        };
        let target = match path[0].as_str() {
            "Crate" => {
                let mut t = Target::Module(0);
                for name in &path[1..] {
                    let Target::Module(m) = t else {
                        return bad(self, format!("`{name}` is inside a type, which `use` can't take apart"), "use the type, and write the rest through it");
                    };
                    match self.inside(m, name) {
                        Some(found) => t = found,
                        None if m == 0 => return bad(self, format!("this program has no `{name}`"), &format!("add `mod {name}` to the main file")),
                        None => {
                            let module = self.modules[m].name.clone();
                            return bad(self, format!("the module `{module}` has no `{name}`"), "see what the module's file declares");
                        }
                    }
                }
                t
            }
            "Nozomi" => {
                let Some(m) = self.std(&path[1]) else {
                    let known: Vec<&str> = STD.iter().map(|s| s.0).collect();
                    return bad(self, format!("the standard library has no `{}` yet", path[1]), &format!("it has {}", known.join(", ")));
                };
                match path.len() {
                    2 => self.std_target(m, last),
                    _ => match self.inside(m, last) {
                        Some(t) if path.len() == 3 => t,
                        _ => return bad(self, format!("`Nozomi.{}` has no `{}`", path[1], path[2..].join(".")), "see its file in `std/`"),
                    },
                }
            }
            "Rust" => return self.error("unsupported", span, "Rust crates can't be used yet".into(), None),
            _ => return bad(self, format!("`{}` isn't a place `use` can start from", path[0]), &format!("write `use Crate.{}`", path.join("."))),
        };
        if self.modules[self.at].declared.contains_key(last) {
            self.error("duplicate-name", span, format!("this file already has its own `{last}`"), None);
        }
        self.uses.insert(last.clone(), target);
    }

    // ------------------------------------------------------------- the walk

    fn resolve_module(&mut self, at: usize) {
        self.at = at;
        self.uses.clear();
        self.locals.clear();
        let mut items = std::mem::take(&mut self.modules[at].items);
        for item in &items {
            if let Stmt::Use { path, span } = item {
                self.use_line(path, span);
            }
        }
        for item in &mut items {
            self.item(item);
        }
        items.retain(|i| !matches!(i, Stmt::Use { .. } | Stmt::Mod { .. }));
        self.modules[at].items = items;
    }

    fn item(&mut self, s: &mut Stmt) {
        let at = self.at;
        match s {
            Stmt::Fns { fns, .. } => {
                for f in fns {
                    self.function(f, &[]);
                    f.name = self.modules[at].full(&f.name);
                }
            }
            Stmt::Struct(d) => {
                d.fields.iter_mut().for_each(|f| self.ty(&mut f.1, &d.generics, &d.span));
                d.name = self.modules[at].full(&d.name);
            }
            Stmt::Enum(d) => {
                for v in &mut d.variants {
                    match &mut v.payload {
                        VariantPayload::None => {}
                        VariantPayload::Tuple(ts) => ts.iter_mut().for_each(|t| self.ty(t, &d.generics, &d.span)),
                        VariantPayload::Record(fs) => fs.iter_mut().for_each(|f| self.ty(&mut f.1, &d.generics, &d.span)),
                    }
                }
                d.name = self.modules[at].full(&d.name);
            }
            Stmt::Trait(d) => {
                d.items.iter_mut().for_each(|i| self.member_item(i, &[]));
                d.name = self.modules[at].full(&d.name);
            }
            Stmt::Impl(d) => {
                let mut generics: Vec<String> = d.bounds.iter().map(|b| b.param.clone()).collect();
                // `impl Stack<T>` names the parameter without a list.
                if let Type::Path { args, .. } = &d.ty {
                    for a in args {
                        if let Type::Path { segments, args } = a {
                            if args.is_empty() && segments.len() == 1 && segments[0].len() == 1 {
                                generics.push(segments[0].clone());
                            }
                        }
                    }
                }
                let short = crate::eval::type_last_name(&d.ty).unwrap_or_default();
                if d.trait_name.is_none() && !self.modules[at].std && !self.modules[at].declared.contains_key(&short) {
                    self.error("foreign-impl", &d.span, format!("`{short}` isn't declared in this file, so it can't get methods here"), Some("write a function that takes it, and call it in a pipe: `x |> f`".into()));
                }
                self.ty(&mut d.ty, &generics, &d.span);
                if let Some(t) = &mut d.trait_name {
                    self.ty(t, &generics, &d.span);
                }
                self.bounds(&mut d.bounds, &d.span);
                d.items.iter_mut().for_each(|i| self.member_item(i, &generics));
            }
            Stmt::Const { name, ty, value, span } => {
                if let Some(t) = ty {
                    self.ty(t, &[], span);
                }
                self.expr(value);
                *name = self.modules[at].full(name);
            }
            Stmt::Val(v) => {
                self.val(v, &[]);
                v.name = self.modules[at].full(&v.name);
            }
            Stmt::Mod { .. } | Stmt::Use { .. } | Stmt::Decl { .. } => {}
            other => {
                if at != 0 {
                    let span = stmt_span(other);
                    self.error("statement-in-module", &span, "a module holds only declarations; statements run in the main file".into(), Some("put it in a function".into()));
                }
                if self.locals.is_empty() {
                    self.locals.push(HashSet::new());
                }
                self.stmt(other);
            }
        }
    }

    /// An item of an `impl` or a `trait`: it keeps its name.
    fn member_item(&mut self, s: &mut Stmt, generics: &[String]) {
        match s {
            Stmt::Fns { fns, .. } => fns.iter_mut().for_each(|f| self.function(f, generics)),
            Stmt::Val(v) => self.val(v, generics),
            _ => {}
        }
    }

    fn val(&mut self, v: &mut ValDef, generics: &[String]) {
        let mut all = generics.to_vec();
        all.extend(v.bounds.iter().map(|b| b.param.clone()));
        self.bounds(&mut v.bounds, &v.span);
        v.params.iter_mut().for_each(|p| self.ty(&mut p.ty, &all, &v.span));
        self.ty(&mut v.ret, &all, &v.span);
    }

    fn bounds(&mut self, bounds: &mut [Bound], span: &Span) {
        for t in bounds.iter_mut().flat_map(|b| &mut b.traits) {
            let names: Vec<String> = t.split('.').map(String::from).collect();
            let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            if let Some((Target::Item(full, _), _)) = self.path(&names, span) {
                *t = full;
            }
        }
    }

    fn function(&mut self, f: &mut FnDef, generics: &[String]) {
        let mut all = generics.to_vec();
        all.extend(f.generics.iter().cloned());
        self.bounds(&mut f.bounds, &f.span);
        self.locals.push(HashSet::new());
        if f.receiver.is_some() {
            self.locals.last_mut().unwrap().insert("self".into());
        }
        for p in &mut f.params {
            if let Some(t) = &mut p.ty {
                self.ty(t, &all, &p.pat.span);
            }
            if let Some(d) = &mut p.default {
                self.expr(d);
            }
            self.pat(&mut p.pat);
        }
        if let Some(t) = &mut f.ret {
            self.ty(t, &all, &f.span);
        }
        self.expr(&mut f.body);
        self.locals.pop();
    }

    fn ty(&mut self, t: &mut Type, generics: &[String], span: &Span) {
        match t {
            Type::Path { segments, args } => {
                args.iter_mut().for_each(|a| self.ty(a, generics, span));
                if segments.len() == 1 && generics.contains(&segments[0]) {
                    return;
                }
                let names: Vec<String> = segments.clone();
                let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                match self.path(&names, span) {
                    Some((Target::Item(full, _), used)) => {
                        segments.splice(..used, [full]);
                    }
                    Some((Target::Module(m), _)) => {
                        let name = self.modules[m].name.clone();
                        self.error("type-mismatch", span, format!("`{name}` is a module, not a type"), None);
                    }
                    None => {}
                }
            }
            Type::Ref { inner, .. } | Type::Slice(inner) | Type::Option(inner) => self.ty(inner, generics, span),
            Type::Array { elem, len } => {
                self.ty(elem, generics, span);
                if let Some(l) = len {
                    self.expr(l);
                }
            }
            Type::Tuple(ts) => ts.iter_mut().for_each(|t| self.ty(t, generics, span)),
            Type::Fn { params, ret } => {
                params.iter_mut().for_each(|t| self.ty(t, generics, span));
                self.ty(ret, generics, span);
            }
            Type::Infer => {}
        }
    }

    fn scope(&mut self, f: impl FnOnce(&mut Self)) {
        self.locals.push(HashSet::new());
        f(self);
        self.locals.pop();
    }
    fn bind(&mut self, name: &str) {
        if let Some(s) = self.locals.last_mut() {
            s.insert(name.to_string());
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let guard = |l: &mut Self, g: &mut Option<Expr>| {
            if let Some(g) = g {
                l.expr(g);
            }
        };
        match s {
            Stmt::Let { pat, ty, value, else_, .. } => {
                if let Some(t) = ty {
                    self.ty(t, &[], &pat.span);
                }
                self.expr(value);
                if let Some(e) = else_ {
                    self.expr(e);
                }
                self.pat(pat);
            }
            Stmt::Fns { fns, .. } => {
                fns.iter().for_each(|f| self.bind(&f.name));
                fns.iter_mut().for_each(|f| self.function(f, &[]));
            }
            Stmt::Const { name, ty, value, span } => {
                if let Some(t) = ty {
                    self.ty(t, &[], span);
                }
                self.expr(value);
                self.bind(name);
            }
            Stmt::Assign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            Stmt::For { pat, iter, body, .. } => {
                self.expr(iter);
                self.scope(|l| {
                    l.pat(pat);
                    l.expr(body);
                });
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond);
                self.expr(body);
            }
            Stmt::Return { value, guard: g, .. } => {
                if let Some(v) = value {
                    self.expr(v);
                }
                guard(self, g);
            }
            Stmt::Next { guard: g, .. } | Stmt::Break { guard: g, .. } => guard(self, g),
            Stmt::Fail { value, guard: g, .. } => {
                self.expr(value);
                guard(self, g);
            }
            Stmt::Expr(e) => self.expr(e),
            Stmt::Struct(_) | Stmt::Enum(_) | Stmt::Impl(_) | Stmt::Trait(_) | Stmt::Decl { .. } | Stmt::Val(_) => {}
            Stmt::Use { span, .. } | Stmt::Mod { span, .. } => {
                let span = span.clone();
                self.error("syntax", &span, "`use` and `mod` go at the top of the file, not in a function".into(), None);
            }
        }
    }

    /// The names it binds go to the innermost scope.
    fn pat(&mut self, p: &mut Pat) {
        match &mut p.kind {
            PatKind::Wild | PatKind::Unit => {}
            PatKind::Bind { name, .. } => self.bind(name),
            PatKind::Lit(e) => self.expr(e),
            PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter_mut().for_each(|p| self.pat(p)),
            PatKind::Variant { name, args, record } => {
                args.iter_mut().for_each(|p| self.pat(p));
                if let Some((fields, _)) = record {
                    self.struct_name(name);
                    fields.iter_mut().for_each(|(_, p)| self.pat(p));
                }
            }
            PatKind::Struct { name, fields, .. } => {
                self.struct_name(name);
                fields.iter_mut().for_each(|(_, p)| self.pat(p));
            }
            PatKind::Slice { before, rest, after } => {
                before.iter_mut().chain(after).for_each(|p| self.pat(p));
                if let Some(Some(n)) = rest {
                    self.bind(n);
                }
            }
            PatKind::As(p, name) => {
                self.pat(p);
                self.bind(name);
            }
        }
    }
    fn struct_name(&mut self, name: &mut String) {
        if let Some(Target::Item(full, Item::Struct)) = self.global(name) {
            *name = full;
        }
    }

    fn block(&mut self, e: &mut Expr) {
        self.scope(|l| l.expr(e));
    }
    fn arms(&mut self, arms: &mut [Arm]) {
        for a in arms {
            self.scope(|l| {
                l.pat(&mut a.pat);
                if let Some(g) = &mut a.guard {
                    l.expr(g);
                }
                l.expr(&mut a.body);
            });
        }
    }
    fn parts(&mut self, parts: &mut [StrPart]) {
        for p in parts {
            if let StrPart::Hole { expr, .. } = p {
                self.expr(expr);
            }
        }
    }

    /// `A.B.c`, if `e` is a dotted path that starts at a name from outside
    /// the function.
    fn dotted(&self, e: &Expr) -> Option<Vec<String>> {
        match &e.kind {
            ExprKind::Name(n) if !self.is_local(n) => Some(vec![n.clone()]),
            ExprKind::Field(b, n) => {
                let mut v = self.dotted(b)?;
                v.push(n.clone());
                Some(v)
            }
            _ => None,
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Field(_, name) = &e.kind {
            self.members.insert(name.clone());
        }
        if let Some(names) = self.dotted(e) {
            let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            // What isn't found here is the checker's to report.
            match self.path(&names, &e.span) {
                Some((Target::Item(full, _), used)) => {
                    let mut at = &mut *e;
                    for name in names[used..].iter().rev() {
                        self.members.insert(name.to_string());
                        let ExprKind::Field(b, _) = &mut at.kind else { unreachable!() };
                        at = b;
                    }
                    at.kind = ExprKind::Name(full);
                }
                Some((Target::Module(m), _)) => {
                    let name = self.modules[m].name.clone();
                    self.error("type-mismatch", &e.span, format!("`{name}` is a module, not a value"), Some(format!("name something in it, as in `{name}.…`")));
                }
                None => names[1..].iter().for_each(|n| drop(self.members.insert(n.to_string()))),
            }
            return;
        }
        match &mut e.kind {
            ExprKind::Unit | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) | ExprKind::Bytes(_) | ExprKind::Name(_) | ExprKind::Variant(_) | ExprKind::OpRef(_) | ExprKind::Todo => {}
            ExprKind::Str(parts) => self.parts(parts),
            ExprKind::Tagged { tag, parts } => {
                if let Some(Target::Item(full, _)) = self.global(tag) {
                    *tag = full;
                }
                self.parts(parts);
            }
            ExprKind::Field(b, _) => self.expr(b),
            ExprKind::Call(f, args) => {
                self.expr(f);
                args.iter_mut().for_each(|a| self.expr(&mut a.value));
            }
            ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Range { start, end, .. } => {
                self.expr(start);
                self.expr(end);
            }
            ExprKind::Unary(_, a) | ExprKind::Ref { expr: a, .. } | ExprKind::Move(a) | ExprKind::Await(a) => self.expr(a),
            ExprKind::Tuple(xs) | ExprKind::Array(xs) => xs.iter_mut().for_each(|x| self.expr(x)),
            ExprKind::Struct { name, fields } => {
                if !name[0].starts_with('.') && name[0] != "Self" {
                    let names: Vec<String> = name.clone();
                    let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
                    if let Some((Target::Item(full, _), used)) = self.path(&names, &e.span) {
                        name.splice(..used, [full]);
                    }
                }
                fields.iter_mut().for_each(|(_, x)| self.expr(x));
            }
            ExprKind::RecordUpdate { base, fields } => {
                self.expr(base);
                fields.iter_mut().for_each(|(_, x)| self.expr(x));
            }
            ExprKind::Closure { params, types, body, .. } => {
                for (p, t) in params.iter().zip(types) {
                    if let Some(t) = t {
                        self.ty(t, &[], &p.span);
                    }
                }
                self.scope(|l| {
                    params.iter_mut().for_each(|p| l.pat(p));
                    l.expr(body);
                });
            }
            ExprKind::Function(arms) => self.arms(arms),
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = else_ {
                    self.block(e);
                }
            }
            ExprKind::IfLet { pat, value, then, else_ } => {
                self.expr(value);
                self.scope(|l| {
                    l.pat(pat);
                    l.expr(then);
                });
                if let Some(e) = else_ {
                    self.block(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                self.arms(arms);
            }
            ExprKind::Block(stmts) => self.scope(|l| stmts.iter_mut().for_each(|s| l.stmt(s))),
            ExprKind::Try { expr, label } => {
                self.expr(expr);
                match label {
                    Some(TryLabel::Context(e)) => self.expr(e),
                    Some(TryLabel::Variant { payload: Some(e), .. }) => self.expr(e),
                    _ => {}
                }
            }
        }
    }
}

fn stmt_span(s: &Stmt) -> Span {
    match s {
        Stmt::Let { span, .. } | Stmt::Assign { span, .. } | Stmt::For { span, .. } | Stmt::While { span, .. } | Stmt::Return { span, .. } | Stmt::Next { span, .. } | Stmt::Break { span, .. } | Stmt::Fail { span, .. } => span.clone(),
        Stmt::Expr(e) => e.span.clone(),
        _ => 0..0,
    }
}

/// `OrderItem` is in `order_item.nz`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// `Order.Status` is shown as `Status` when a value is printed.
pub fn short_name(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}
