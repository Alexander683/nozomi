//! The places in a program that have a type, written or not.

use super::*;

/// How the type is written there.
#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    /// `let name: T = …`
    Name,
    /// `(name: T)`
    Parameter,
    /// `~(name: T)`
    Label,
    /// The type of a constant, whose value starts here.
    Constant(usize),
    /// `name<T>`: the type parameters of a function, not its type.
    Generics,
    /// The result of a function whose body starts here.
    Result(usize),
}

pub struct Open {
    pub place: Place,
    pub span: Span,
    ty: Ty,
    is_main: bool,
    /// `T: Ord`: the type parameters that a function has already.
    pub generics: String,
    /// What a result has in front of its type.
    borrow: &'static str,
}

/// Each place of a program without errors, in order, with its type. `names`
/// gives the name that a type has where it is used.
pub fn open_types(file: &File, name: impl Fn(&Span, &str) -> Option<String>) -> Vec<(Open, String)> {
    let mut c = Checker::new();
    c.open = Some(Vec::new());
    c.check(file);
    let mut open = c.open.take().unwrap_or_default();
    open.sort_by_key(|o| o.span.start);
    // A type that can be any type gets the name of a type parameter.
    let (mut names, mut letters, mut outer) = (HashMap::new(), Vec::new(), 0..0);
    let mut all = Vec::new();
    for o in open {
        if o.place == Place::Generics && o.span.start >= outer.end {
            (letters, outer) = (Vec::new(), o.span.clone());
        }
        let new = c.name_vars(&o.ty, &mut names, &mut letters);
        if o.is_main {
            // Its arguments are text if nothing else says what they are.
            names.values_mut().filter(|t| new.iter().any(|n| **t == con(n))).for_each(|t| *t = con("String"));
            continue;
        }
        let text = if o.place == Place::Generics {
            new.join(", ")
        } else {
            o.borrow.to_string() + &c.show(&renamed(&c.subst_vars(&o.ty, &names), &|n| name(&o.span, n)))
        };
        all.push((o, text));
    }
    all
}

/// `.name` and `_ + 1` are closures without a written parameter.
pub(super) fn is_shorthand(p: &Pat) -> bool {
    let PatKind::Bind { name, .. } = &p.kind else { return false };
    let is_hole = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_digit());
    name == nozomi_syntax::parser::SHORTHAND || name.strip_prefix('_').is_some_and(is_hole)
}

fn renamed(ty: &Ty, name: &impl Fn(&str) -> Option<String>) -> Ty {
    let all = |types: &[Ty]| types.iter().map(|t| renamed(t, name)).collect();
    match ty {
        Ty::Con(n, items) => Ty::Con(name(n).unwrap_or_else(|| n.clone()), all(items)),
        Ty::Tuple(items) => Ty::Tuple(all(items)),
        Ty::Fn(params, result) => {
            let params = params.iter().map(|p| FnParam { ty: renamed(&p.ty, name), ..p.clone() }).collect();
            Ty::Fn(params, Box::new(renamed(result, name)))
        }
        other => other.clone(),
    }
}

impl Checker<'_> {
    pub(super) fn note_open(&mut self, place: Place, span: &Span, ty: &Ty) {
        if let Some(open) = &mut self.open {
            open.push(Open {
                place,
                span: span.clone(),
                ty: ty.clone(),
                is_main: false,
                generics: String::new(),
                borrow: "",
            });
        }
    }

    pub(super) fn note_result(&mut self, def: &FnDef, ty: &Ty) {
        self.note_open(Place::Result(def.body.span.start), &def.span, ty);
        // Types have no borrows here; one in a result comes from an interface.
        let (Some(open), Some(Type::Ref { mutable, .. })) = (&mut self.open, &def.ret) else { return };
        open.last_mut().unwrap().borrow = if *mutable { "&mut " } else { "&" };
    }

    pub(super) fn note_generics(&mut self, def: &FnDef, params: &[FnParam], result: &Ty) {
        if let Some(open) = &mut self.open {
            let ty = Ty::Fn(params.to_vec(), Box::new(result.clone()));
            let bounds = |t: &String| def.bounds.iter().find(|b| b.param == *t).map_or(vec![], |b| b.traits.clone());
            let generic = |t: &String| match bounds(t).as_slice() {
                [] => t.clone(),
                traits => format!("{t}: {}", traits.join(" + ")),
            };
            let generics = def.generics.iter().map(generic).collect::<Vec<_>>().join(", ");
            let is_main = def.name == "main";
            open.push(Open { place: Place::Generics, span: def.span.clone(), ty, is_main, generics, borrow: "" });
        }
    }

    /// Names the types that can be any type, and gives the new names.
    fn name_vars(&self, ty: &Ty, names: &mut HashMap<u32, Ty>, letters: &mut Vec<String>) -> Vec<String> {
        match self.resolve(ty) {
            Ty::Var(v) if names.contains_key(&v) => vec![],
            Ty::Var(v) if self.vars[v as usize].kind == Kind::Float => {
                names.insert(v, con("f64"));
                vec![]
            }
            Ty::Var(v) => {
                let letter = self.free_letter(letters);
                names.insert(v, con(&letter));
                letters.push(letter.clone());
                vec![letter]
            }
            Ty::Con(_, items) | Ty::Tuple(items) => {
                items.iter().flat_map(|t| self.name_vars(t, names, letters)).collect()
            }
            Ty::Fn(params, result) => {
                let types = params.iter().map(|p| &p.ty).chain([&*result]);
                types.flat_map(|t| self.name_vars(t, names, letters)).collect()
            }
            Ty::Param(_) | Ty::Error => vec![],
        }
    }

    fn free_letter(&self, letters: &[String]) -> String {
        let is_free = |name: &String| !letters.contains(name) && !self.params.iter().any(|p| p.name == *name);
        let all = ('A'..='Z').map(String::from);
        all.chain((1..).map(|n| format!("T{n}"))).find(is_free).expect("an endless list")
    }
}
