//! The formatter. M0 requires every doc example to "format to itself"
//! (`roadmap.md`, M0 row).
//!
//! What the formatter owns, per "## `nozomi fmt`" in `toolchain.md`:
//! indentation width (always two spaces per level, D198/D204), where long
//! lines break (80 columns, D298), blank lines, and spacing inside a line —
//! while leaving alone the spacing the grammar gives meaning to: a `(` or
//! `[` that touches the expression before it is a call or index, and after
//! a space it starts a new argument (D169); a binary operator has a space
//! on both sides or on neither (D210). Nesting is grammar, so the formatter
//! never changes indentation depth (D204) — it changes the *width* of each
//! level to two spaces, which is all D198 gives the formatter. The
//! canonical-form rewrites (`.iter()` removal, `*%`, `else .V`, pipes, …) are
//! spacing- and spelling-level work that comes with the constructs they
//! touch.
//!
//! Session 2 owns **indentation**: every line that starts a statement or a
//! block (a layout boundary — a NEWLINE, INDENT or DEDENT precedes its
//! first token) is re-emitted with `depth × 2` spaces of indentation, where
//! `depth` is the number of blocks layout has open at that line. Continuation
//! lines — chain lines (`.method`), deeper lines that continue a header or
//! call above, and lines inside brackets that attach — keep their indent;
//! "where long lines break" is a later session. Comment-only and empty lines
//! keep their indent too (they never affect layout, so their width is free).
//!
//! Session 3 owns **spacing around operators** (D210): every binary operator
//! and assignment operator (`BinOp` and `AssignStmt` nodes in the tree) gets
//! exactly one space on both sides, so `a+b`, `a -b` and `a  *  b` become
//! `a + b`, `a - b` and `a * b`. The tree names the operator's role, so a
//! prefix operator (`-x`, `!flag`, `&mut place`) is never touched. A gap
//! that crosses a line (the operator ends the line) and a gap that holds a
//! comment keep their bytes; so does the alignment before a trailing comment.
//!
//! Session 6 owns **spacing around commas** (D145/D210): a comma gets no
//! space before it and exactly one space after it (`f(a ,b)` → `f(a, b)`),
//! in method calls, struct literals, tuples, parameter lists and generic
//! lists alike — every fixture writes `, `, so that is the canonical
//! spelling. The pass runs after `call_spacing`, so the commas inside a
//! juxtaposed rewrite have already gone; the same line-only constraints as
//! operator spacing apply: a comma at the end of a line keeps its break, and
//! a gap that holds a comment keeps its bytes.
//!
//! Session 7 owns **spacing around colons**. The canonical spelling depends
//! on the colon's role, which the tree names by the colon's parent: a `val`
//! line's colon (`val cost : &[u8] -> usize`, D199) and a definition's
//! result annotation (`let subtotal (items: &[Item]) : Money =`, D212) get
//! one space on both sides; a label's colon (`~port:u16` and `~port:6543`,
//! D158/D199) touches on both sides; every other colon — a binding's type
//! annotation (`let n: u32`, D44), a struct field, a struct-literal field,
//! a parameter annotation (`(items: Type)`), a `const` item and a generics
//! bound (`<T: Bound>`) — gets no space before it and exactly one space
//! after it. The same line-only constraints as the other spacing passes.
//!
//! match arms. The `|` of an
//! or-pattern (an `OrPattern` node, e.g. `(.Hr | .Si | .At, [only])`,
//! D182) is a direct token child of the OrPattern, so the arm-spacing pass
//! now walks OrPattern nodes too: one space on both sides of the `|`.
//!
//! Session 9 owns **spacing around braces**. Braces mean only named
//! fields (D198: `unsafe` takes an expression or an indented block, so a
//! block never uses `{`), and every named-field group — a struct literal
//! (`Point { x: 0 }`), a record update (`{ order with status: .Pending }`),
//! a record pattern (`| .Rect { width, height }`), a field view
//! (`&mut self { log }`) and a closure pattern parameter (`fun { x, .. }`)
//! — gets exactly one space before the `{` (when it is not at the start of
//! a line) and one space after the `{` and before the `}`. The same
//! line-only constraints as the other spacing passes: a gap holding a
//! comment or crossing a line keeps its bytes. Empty braces get one space
//! too (`Foo{}` → `Foo { }`) — no doc example spells empty braces, so the
//! uniform rule is the simplest choice. `#{…}` is one lexer token (D302),
//! so string interpolation is never touched.
//!
//! Session 10 owns **path and dot spacing** and **`in`/`else` keyword
//! spacing**. A path's `::` touches on both sides (`sqlite::sqlite3`,
//! the turbofish `::<T>`), and a dot touches what follows (`items.len`,
//! `else .ReadSource`, `...`). Before a *lower-case* name a dot is a
//! continued chain (D210), so its left side touches too
//! (`items . len` → `items.len`); before an *upper-case* name it is a
//! variant access and the space-or-touch spelling is meaning, so the
//! author's left side is kept (`status: .Pending` and
//! `key_down(.Right)` stay as written). The `in` keyword (a `for`
//! collection, a `let … in` body opener, D204) and the `else` keyword
//! (`if … then … else …`, `let … else`) get exactly one space on both
//! sides; the same line-only constraints as the other spacing passes
//! apply (an `in`/`else` at the end of a line keeps its break).
//!
//! Session 11 owns **`then` keyword spacing** (one space on both sides:
//! `if c then …`, D204 — the same line-only constraints as `in`/`else`)
//! and **type-arrow `->` spacing** (one space on both sides, D199/D215:
//! `val cost : &[u8] -> usize`). The `->` is a direct token child of the
//! `TypeArrow` node (the parser opens it before taking the arrow), so it
//! joins the arm-spacing pass's tree walk; an `->` at the end of a line
//! keeps its break. Session 8 also owns **`=` spacing**: every `=` whose role the tree names
//! by its parent — a binding's value (`let n = 5`, D44), a definition's
//! body (`let f x = …`), a `const` item, a `type`/`distinct` alias and a
//! labelled parameter's default (`~port:u16 = 5432`, D216; `~(workers =
//! 4)`) — gets exactly one space on both sides. The same line-only
//! constraints as operator spacing: an `=` at the end of a line (D204: it
//! opens a block) keeps its break, and a gap holding a comment keeps its
//! bytes.
//!
//! Session 5 owns **spacing in match arms**. An arm's structural tokens —
//! the `|` that opens it, the `when` guard keyword, the `<-` of a `select`
//! channel (two tokens, D291) and the `->` before the body — each get one
//! space on both sides, with the two halves of `<-` touching, so
//! `|.A->"x"` and `| _ when f->"y"` become `| .A -> "x"` and `| _ when f ->
//! "y"`. The same line-only constraints as operator spacing apply: an `->`
//! that ends a line keeps its break, and a gap that holds a comment keeps
//! its bytes. The commas of a method call are owned by session 6; the
//! or-pattern `|` was picked up by session 8 above. Session 11 extends the
//! pass to **type arrows**: a `TypeArrow` node's `->` is a direct token
//! child too, and gets the same one-space-on-both-sides spelling.
//!
//! Session 4 owns **spacing inside calls** (D169/D210). Spacing is grammar:
//! a `(` that touches the expression before it is a call's argument list,
//! and after a space it starts a new argument. The canonical spellings are:
//! - a free function (a name or path, not a `.method`) takes its arguments
//!   juxtaposed, so a touching `(` after it is rewritten: `log("hi")` →
//!   `log "hi"`, `f(a, b)` → `f a b`; a zero-argument call keeps ` ()`
//!   (D298), so `now()` → `now ()`. A method keeps its touching parentheses
//!   and commas (`order.total()`, `carrier.track(order.id)`), untouched.
//! - a parenthesised *argument* whose content is a single atom (a path or
//!   method call, a literal) loses the parentheses when the callee is a
//!   free function: `serve (pool.share())` → `serve pool.share()`; and
//!   joins to the method when the callee ends in `.name`: `carrier.track
//!   (order.id)` → `carrier.track(order.id)` (a method name followed by a
//!   space and `(` is an error, D169). Arguments that are not atoms keep
//!   their parentheses: `shift (-1)`, `area (w + 1) h`, `order.id
//!   (Time::now ())` (a nested juxtaposed call), `(self.on_click) event`
//!   (a parenthesised-expression callee, D210). Which of a callee's `.name`
//!   is a method and which is a field is a type question the formatter
//!   cannot answer, so a spaced `.name (atom)` always joins; the docs' own
//!   examples only ever spell a field access with a nested call after it.
//!
//! Session 12 owns **statement-`if` line breaking** (D263/D307: the
//! formatter puts a statement `if` on one line whenever it fits in 80
//! columns, and on two lines otherwise, so there is still one spelling) and
//! **blank lines**. A statement-level `if` (its parent is a `Block` or the
//! `File`) with no `else` and a body of exactly one statement: the `if …
//! then` header and the statement join onto one line when the joined line is
//! at most 80 columns, and a one-line `if` wider than 80 columns breaks
//! after its `then` (the body line's width is decided by the indentation
//! pass, which sees the deeper line as a block). Anything else — an `if`
//! with `else`, a multi-statement body, a body whose statement spans lines,
//! or a gap holding a comment — keeps its lines. Blank lines: the docs give
//! the formatter blank lines but no canonical rule (no doc example spells
//! one), so the simplest choice is taken — a run of consecutive empty lines
//! collapses to one. See the DESIGN-Q below.
//!
//! Task 15, session 1 owns **`.iter()` removal** (D264, D80/D275): a
//! `.iter()` before an iterator method comes off (`orders.iter().map(f)`
//! → `orders.map(f)`), and one before a `for` collection comes off too
//! (`for x in xs.iter()` → `for x in xs`). A bare `xs.iter()` used as a
//! value keeps its spelling — the docs only spell the two removals. The
//! remaining Canonical Form rewrites come one per session (task 15).
//!
//! Task 15, session 2 owns **`unless` removal** (D38: `unless` is removed,
//! `if !` is the one way to negate): an ident `unless` in front of a
//! condition becomes `if !` (`unless done` → `if !done`, `unless c then a
//! else b` → `if !c then a else b`). The rest of the condition and the
//! `then`/`else` spelling is untouched, and a member access `.unless` (a
//! field or variant named `unless`) is left alone. Since `unless` is not a
//! keyword, the pass is a pure token rewrite; the condition follows the
//! same canonical spelling as under `if`.
//!
//! Task 15, session 3 owns **`.iter_mut()` before `for`** (D275: `&mut
//! place` borrows it mutably): `for x in xs.iter_mut()` becomes `for x in
//! &mut xs`. Only the `for`-collection spelling is canonical — `.iter_mut()`
//! before an iterator method (the `.iter()` removal's chain case) and a
//! bare `xs.iter_mut()` used as a value keep their spelling, because the
//! docs only spell the `for` rewrite.
//!
//! Task 15, session 4 owns **`match &x` → `match x`** (D275/D78: a place
//! after `match` is borrowed, so the shared borrow is redundant). `&mut`
//! and `move` are kept — `match &mut place` and `match move place` are the
//! canonical spellings for the mutably-borrowed and consumed cases.
//!
//! Task 15, session 5 owns **`try x.map_err(E::V)` / `try x.ok_or(E::V)` → `try x else .V`**
//! (D259/D62: the labelled `?` replaces the combinator spellings, on
//! Result and on Option). Only the `E::V` argument shape is rewritten —
//! the docs spell `.map_err(E::V)?` and `.ok_or(E::V)?`; a bare-ident
//! argument (a value, not a variant constructor) and a `.map_err` without
//! a following `?` keep the author's spelling.
//!
//! Task 15, session 10 owns **parentheses around an atom removal** (D210:
//! "parentheses around an atom" is non-canonical): `let n = (42)` becomes
//! `let n = 42`, `(a.b)` becomes `a.b`. The atom shape is the one
//! `call_spacing` owns; a juxtaposed call inside the parens (`(foo x)`),
//! a non-atom (`(-1)`), empty `()` (D298) and the callee position
//! (`(self.on_click) event`) keep their parentheses. The parenthesised
//! *call* spelling (`String::from("Ada")` → `String::from "Ada"`) was
//! already owned by session 4's `call_spacing`.
//!
//! Task 15, session 14 owns **the closure rewrites** (D183/D185): a
//! closure whose whole body matches on its one parameter becomes
//! `function` (the scrutinee must be the parameter itself; a tuple or
//! struct pattern matches too, D186; the first arm must start on its own
//! line — one arm per line), and a closure that only applies an operator
//! to its two parameters becomes the operator reference (`fun a b -> a +
//! b` → `(+)`; swapped operands keep their spelling). `move fun` / `async
//! fun` keep their prefix and rewrite the inner closure. The parser's
//! `operator_ref_ahead` grew to every operator `binop_prec` accepts, so
//! `(==)`, `(|>)` and `(&&)` are operator references too (D185).
//!
//! Task 15, session 16 owns **`where` clause → angle brackets** (D41/D215):
//! a `where` clause moves into the angle brackets after the declaration's
//! name (`let f x where T: Shape =` → `let f<T: Shape> x =`). The clause is
//! the run of tokens after the `where` ident up to the `=` that opens the
//! body (D204) or to the end of the `where` line (a `val` line or an item
//! header ends there), and the whitespace-only gaps around the clause are
//! consumed so the rewrite leaves no double or trailing space. A bound whose leading
//! name matches an existing generics entry replaces that entry (`f<T>
//! where T: Shape` → `f<T: Shape>`); a bound that matches nothing is
//! appended (`f<T> where U: Ord` → `f<T, U: Ord>`). Kept: `.where` (a member
//! access), `where::foo` (a path segment), a `where` in the declaration's
//! name position (`let where x =`), a bare `where` with no bound, and a
//! comment inside the clause or inside the generics list (the rewrite would
//! eat or rebuild it).
//!
//! Task 15, session 15 owns **`Option<T>` → `T?`** (D140: "`T?` is the one
//! spelling of `Option<T>`"). Every `Option` ident that opens a generics
//! list in a type position becomes `T?` — binding annotations, `val` lines,
//! struct fields, parameter and labelled-parameter types, `const` items,
//! `type` aliases and array element types; a flat list inside
//! `Vector<Option<u32>>` or a `Params` group is rewritten too. A reference
//! to an option is `&(User?)` (D140), so `&`/`*mut`/`*const` pointees are
//! parenthesised. Nested `Option`s reach their fixed point (`u32??`) because
//! the pass reruns until no edit applies. Declaration names (`struct
//! Option<T>`), expression paths (`let y = Option<User>`) and path segments
//! (`std::Option<User>`) keep their spelling; a top-level comma (`Option<A,
//! B>`) and a comment inside the span also keep the author's spelling.
//!
//! Task 15, session 17 owns **`&` on a read-only argument removal**
//! (D256: "A written `&` on a read-only argument is non-canonical, and the
//! formatter removes it"). A `Prefix` whose operator is `&` — and whose next
//! token is not `mut`, since `&mut` is always written — loses the `&` and the
//! same-line whitespace gap between it and its operand when the Prefix sits
//! inside an argument (`Arg` node) of a call: `report &order carrier` →
//! `report order carrier`, `f(&x, y)` → `f x y` (call_spacing juxtaposes
//! first), `carrier.label_for(&order)` → `carrier.label_for(order)` (a method
//! keeps its parentheses, D298), `serve (&order)` → `serve (order)` and then
//! `serve order` (the parentheses around an atom go, D210). Kept: `&mut` in
//! any position, a `&` that is not an argument — a binding's value
//! (`let y = &x`), a `&self` receiver (a `Receiver` node), a `for` collection
//! and a `match` scrutinee outside an argument (the `match_borrow_removal`
//! pass owns the inside-argument case too, idempotently) — and a comment in
//! the gap between `&` and the operand, which keeps its bytes.
//!
//! Task 15, session 18 owns **`Status::Pending` → `.Pending` wherever
//! that resolves** (D257: `.V` works everywhere — with no expected type
//! written it resolves to the one enum in scope that has a variant of
//! that name, and when two enums do, the error names both and never
//! chooses silently, so the path `Job::Queued` is the canonical spelling
//! there). The formatter cannot see the whole scope, so the guard is
//! file-local: every `enum` item declared in the same file contributes
//! its name (the token after the `enum` keyword) and its variant names
//! (the token after each `|`, D182) to a map, and a path whose token
//! children are exactly `E`, `::` and `V` — both names starting with a
//! capital letter, since enum names and variants are PascalCase
//! (D16/D182) — is rewritten to `.V` exactly when the file declares one
//! enum named `E` that has the variant `V`. The gap between the tokens
//! must be whitespace on one line; a comment or a line break keeps its
//! bytes. Kept, with the reason: a path when no enum in the file declares
//! the variant (`.V` would not resolve — `Job::Queued` with `Job` and
//! `Ticket` both declaring it, `T::IS_COPY` where `T` is a type
//! parameter, `sqlite::SQLITE_OK` whose first segment is lower-case);
//! a qualified path (`a::b::Status::Pending`) or a path carrying a
//! member chain or a generics list (the guard wants exactly the three
//! tokens); `Self::Pending` (`Self` names the impl's type, not a
//! declared enum); a `use`-imported enum (the file cannot see its
//! variants, so uniqueness is unknown); and the built-in variants written
//! bare (D65: `Some`, `None`, `Ok`, `Err`) are not special-cased — the
//! formatter cannot tell which enum is the built-in one, and a file that
//! declares them gets the uniform `.V` spelling. This pass runs after
//! `labelled_try_removal` (session 5): `try x.map_err(E::V)` → `try x else .V`
//! needs the `E::V` path shape intact first.
//!
//! Task 15, session 21 owns **`.clone()` on an `Rc` → `.share()`**
//! (D82: `Rc` and `Arc` don't implement `Clone`, so a `.clone()` on one is
//! the non-canonical spelling of the reference-count increment
//! `.share()`). The formatter cannot see types, so the guard is file-local
//! on the D256/D278 precedent: pass 1 collects every name bound to an
//! `Rc`/`Arc` in this file — a binding whose annotation opens an `Rc` or
//! `Arc` generics list (`let texture: Arc<Texture> = …`) and a binding
//! whose value is an `Rc::new` / `Arc::new` path (`let clicks = Rc::new
//! (…)`); pass 2 renames the `clone` token of a `.clone()` member call
//! whose receiver is exactly one of those names to `share` — the touching
//! form (`texture.clone()`) and the juxtaposed spaced form
//! (`texture.clone ()`, D206) alike. Kept, with the reason: a `.clone()` on
//! any other name — a deep copy is still `.clone()` (D81: `pixels.clone()`),
//! and a file without an `Rc`/`Arc` binding rewrites nothing; a receiver
//! chain or field (`self.texture.clone()`, `make ().clone()`) — the
//! formatter cannot see the field's type; and a `.clone()` with an argument
//! or a comment inside the `()`.
//!
//! DESIGN-Q: D210 allows "a space on both sides or on neither" for a binary
//! operator; the formatter normalises the touching spelling to one space on
//! both sides, because every fixture writes both sides. The owner may prefer
//! to keep an author's touching spelling instead.
//!
//! The formatter works on the layout pass, so it formats broken code too;
//! an inconsistent indent that layout rejects keeps the depth it dedents
//! onto.

use crate::layout::{layout, EventKind};
use crate::lexer::{lex, Keyword, Punct, Token, TokenKind, TriviaKind};
use crate::tree::{NodeKind, Tree};

/// Format `source` canonically.
///
/// Owns indentation (two spaces per block level, D198/D204), the spacing
/// around operators (one space on both sides, D210), the canonical call
/// spellings (D169/D210), match-arm head and or-pattern `|` spacing, comma
/// spacing (no space before, one space after, D145), colon spacing
/// (D44/D158/D199/D212) and `=` spacing (one space on both sides: binding
/// values, definition bodies, `const` items, type aliases and
/// labelled-parameter defaults, D44/D216), brace spacing (one space
/// around `{`/`}` named-field groups, D198), path and dot spacing
/// (`::` touching, a dot touching what follows, a lower-case chain's
/// left side touching, D210), `in`/`else`/`then` keyword spacing (one space
/// on both sides) and type-arrow `->` spacing (one space on both sides,
/// D199/D215), statement-`if` line breaking (one line when it fits in 80
/// columns, two otherwise, D263/D307) and blank lines (a run of empty
/// lines collapses to one). Everything else — continuation-line breaks and
/// other spacing inside a line — is left as the author wrote it until a
/// later session.
pub fn format(source: &str) -> String {
    format_report(source).0
}

/// The formatter's passes, in order, with the name each rewritten region
/// is reported under ("## Canonical Form" in `toolchain.md`: CI runs
/// `nozomi check --canonical`, which reports what is left with the symbolic
/// code `non-canonical`).
const PASSES: &[(&str, fn(&str) -> String)] = &[
    ("call_spacing", call_spacing),
    ("call_borrow_removal", call_borrow_removal),
    ("box_new_removal", box_new_removal),
    ("atom_paren_removal", atom_paren_removal),
    ("pipe_canonicalization", pipe_canonicalization),
    ("iter_removal", iter_removal),
    ("iter_mut_removal", iter_mut_removal),
    ("into_iter_removal", into_iter_removal),
    ("unless_removal", unless_removal),
    ("match_borrow_removal", match_borrow_removal),
    ("closure_canonicalization", closure_canonicalization),
    ("labelled_try_removal", labelled_try_removal),
    ("wrapping_op_removal", wrapping_op_removal),
    ("deref_assign_removal", deref_assign_removal),
    ("literal_suffix_removal", literal_suffix_removal),
    ("into_removal", into_removal),
    ("optional_type_removal", optional_type_removal),
    ("variant_path_removal", variant_path_removal),
    ("rc_clone_removal", rc_clone_removal),
    ("where_clause_removal", where_clause_removal),
    ("let_in_canonicalization", let_in_canonicalization),
    ("operator_spacing", operator_spacing),
    ("arm_spacing", arm_spacing),
    ("comma_spacing", comma_spacing),
    ("colon_spacing", colon_spacing),
    ("equals_spacing", equals_spacing),
    ("brace_spacing", brace_spacing),
    ("dot_colon_spacing", dot_colon_spacing),
    ("keyword_spacing", keyword_spacing),
    ("statement_if_lines", statement_if_lines),
    ("blank_lines", blank_lines),
    ("indentation", indentation),
];

/// A region the formatter rewrote: the pass that rewrote it, and the byte
/// range it covers in the original source. `start` is the first byte that
/// differs (the report's position points at the rewrite, not at the line's
/// start), `end` the end of the changed region.
#[derive(Debug)]
pub struct CanonicalChange {
    pub pass: &'static str,
    pub start: usize,
    pub end: usize,
}

/// Format `source` and report every rewritten region, in source order,
/// naming the pass that rewrote it. The parser has no symbolic codes and
/// the formatter's edits are whitespace ranges, so one `non-canonical`
/// code naming the pass is the simplest report ("## Canonical Form":
/// `nozomi check --canonical`). Regions from different passes that overlap
/// are merged into one, keeping the first pass's name.
pub fn format_report(source: &str) -> (String, Vec<CanonicalChange>) {
    let mut cur = source.to_string();
    // Every pass's line-diff regions, in that pass's input coordinates, so
    // a later pass's region can be mapped back to the original source.
    let mut steps: Vec<Vec<Region>> = Vec::with_capacity(PASSES.len());
    let mut changes: Vec<(usize, usize, &'static str)> = Vec::new();
    for (name, pass) in PASSES {
        let next = pass(&cur);
        if next == cur {
            steps.push(Vec::new());
            continue;
        }
            let regions = diff_regions(&cur, &next);
        for &(os, oe, ns, ne) in &regions {
            // The first byte that differs inside the region.
            let prefix = cur[os..oe]
                .bytes()
                .zip(next[ns..ne].bytes())
                .take_while(|(a, b)| a == b)
                .count();
            // Map the boundary back to the original source through every
            // earlier pass's diff (each maps its input to its output).
            let mut start = os + prefix;
            let mut end = oe;
            for step in steps.iter().rev() {
                start = invert_point(start, step);
                end = invert_point(end, step);
            }
            if end < start {
                end = start;
            }
            changes.push((start, end, name));
        }
        steps.push(regions);
        cur = next;
    }
    changes.sort_by_key(|(start, _, _)| *start);
    let mut merged: Vec<CanonicalChange> = Vec::new();
    for (start, end, pass) in changes {
        if let Some(last) = merged.last_mut() {
            if start <= last.end {
                last.end = last.end.max(end);
                continue;
            }
        }
        merged.push(CanonicalChange { pass, start, end });
    }
    (cur, merged)
}

/// One changed region between two versions of the text: the old byte range
/// `[os, oe)` corresponds to the new byte range `[ns, ne)`.
type Region = (usize, usize, usize, usize);

/// Split the difference between `old` and `new` into changed regions, one
/// per run of differing lines (an LCS on lines). Lines keep their trailing
/// newline (`split_inclusive`), so every region covers whole lines.
fn diff_regions(old: &str, new: &str) -> Vec<Region> {
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let n = old_lines.len();
    let m = new_lines.len();
    let mut old_starts = Vec::with_capacity(n + 1);
    let mut acc = 0usize;
    for line in &old_lines {
        old_starts.push(acc);
        acc += line.len();
    }
    old_starts.push(acc);
    let mut new_starts = Vec::with_capacity(m + 1);
    let mut acc = 0usize;
    for line in &new_lines {
        new_starts.push(acc);
        acc += line.len();
    }
    new_starts.push(acc);

    // LCS length table, then a backtrack that pairs equal lines.
    let mut dp = vec![0u32; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * (m + 1) + j] = if old_lines[i] == new_lines[j] {
                dp[(i + 1) * (m + 1) + j + 1] + 1
            } else {
                dp[(i + 1) * (m + 1) + j].max(dp[i * (m + 1) + j + 1])
            };
        }
    }
    let mut regions = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut open: Option<(usize, usize)> = None;
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            if let Some((oi, nj)) = open.take() {
                regions.push((old_starts[oi], old_starts[i], new_starts[nj], new_starts[j]));
            }
            i += 1;
            j += 1;
        } else if dp[(i + 1) * (m + 1) + j] >= dp[i * (m + 1) + j + 1] {
            if open.is_none() {
                open = Some((i, j));
            }
            i += 1;
        } else {
            if open.is_none() {
                open = Some((i, j));
            }
            j += 1;
        }
    }
    // Whatever is left is one changed region: a deletion when only old
    // lines remain, an insertion when only new lines remain. The region
    // runs to the end of both texts, so its ends are the last offsets.
    if let Some((oi, nj)) = open {
        regions.push((old_starts[oi], old_starts[n], new_starts[nj], new_starts[m]));
    } else if i < n || j < m {
        regions.push((old_starts[i], old_starts[n], new_starts[j], new_starts[m]));
    }
    regions
}

/// Map an offset in the newer version of a diff back to the older one: a
/// point inside a changed region lands inside the region's old range (the
/// region's bytes are not one-to-one), and a point outside shifts by the
/// region's length delta.
fn invert_point(q: usize, regions: &[Region]) -> usize {
    let mut p = q as isize;
    for &(os, oe, ns, ne) in regions {
        if q < ns {
            return p.max(0) as usize;
        } else if q < ne {
            return (os as isize + (q - ns) as isize).min(oe as isize).max(0) as usize;
        } else {
            // The point is past the region: shift by its length delta, which
            // is negative when the region grew (an insertion).
            p += oe as isize - ne as isize;
        }
    }
    p.max(0) as usize
}

/// The layout pass: every line that starts a statement or a block (a
/// layout boundary) is re-emitted with `depth × 2` spaces of indentation
/// (D198/D204); continuation, comment and empty lines keep their bytes.
fn indentation(source: &str) -> String {
    let lexed = lex(&source);
    let layouted = layout(&lexed);

    // Pass 1: walk the layout events. INDENT/DEDENT move the block depth;
    // a NEWLINE or an INDENT means a boundary, so the next line starts a
    // statement or block. Record, per physical line: whether it is a
    // boundary line and the block depth at its tokens.
    let mut line_info = vec![(false, 0u32); lexed.lines.len()];
    let mut depth = 0u32;
    let mut pending_boundary = false;
    let mut prev_line: Option<u32> = None;
    for event in &layouted.events {
        match event.kind {
            // INDENT opens a block; it also marks a boundary: mid-stream an
            // INDENT always follows the NEWLINE of the header line, but the
            // first line of a file gets an INDENT with no NEWLINE before it
            // (layout's `open_first`), and that line is a boundary too.
            EventKind::Indent => {
                depth += 1;
                pending_boundary = true;
            }
            EventKind::Dedent => depth = depth.saturating_sub(1),
            EventKind::Newline => pending_boundary = true,
            EventKind::Token => {
                let line = lexed.tokens[event.token as usize].line;
                if prev_line != Some(line) {
                    // The first token of a new physical line. A multi-line
                    // token's later lines carry no tokens and stay as they
                    // are (they are part of the token's text).
                    let index = (line - 1) as usize;
                    if index < line_info.len() {
                        line_info[index] = (pending_boundary, depth);
                    }
                    pending_boundary = false;
                }
                prev_line = Some(line);
            }
        }
    }

    // Pass 2: rewrite the leading indentation of every boundary line to
    // two spaces per open block. Continuation, comment and empty lines keep
    // their bytes. `source` here is the spacing-fixed text from pass 0; the
    // line indices from the events match it because pass 0 only rewrites
    // whitespace within a line.
    let mut out = String::with_capacity(source.len() + 16);
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if index < line_info.len() && line_info[index].0 && !line.trim().is_empty() {
            let level = line_info[index].1;
            out.push_str(&" ".repeat((level * 2) as usize));
            out.push_str(line.trim_start());
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Apply `(start, end, replacement)` edits left to right; an edit that
/// starts before the previous replacement ended is skipped so the pass
/// never panics.
fn apply_edits(source: &str, mut edits: Vec<(usize, usize, impl AsRef<str>)>) -> String {
    if edits.is_empty() {
        return source.to_string();
    }
    // Sort by the range only: the replacement type need not be Ord.
    edits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out = String::with_capacity(source.len() + 16);
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        if start < cursor {
            continue;
        }
        out.push_str(&source[cursor..start]);
        out.push_str(replacement.as_ref());
        cursor = end;
    }
    out.push_str(&source[cursor..]);
    out
}

/// Pass 0: spacing inside calls (D169, D210).
///
/// Two tree shapes carry the call spellings:
/// - a **touching** argument list, `f(x)` / `m(x)`: an `Arg` node whose
///   first token child is a `(` that touches the token before it. The
///   parser opens that `Arg` inside the callee's `Path` for a free
///   function and inside a `Member` for a method, so the parent's kind
///   tells the two apart. A method keeps its parentheses; a free function
///   gets the juxtaposed spelling (`log("hi")` → `log "hi"`, commas
///   become spaces, `f()` → `f ()`).
/// - a **spaced** argument `(x)`: a `Parens` node inside a `Path` inside
///   an `Arg` (the argument's own parentheses, as in `serve (x)`). When
///   the content is a single atom (a `Path` — name, path, field access or
///   method call — or a literal token), the parentheses are removed if the
///   callee is a free function, or joined to the callee if it ends in a
///   `Member` (a method name followed by a space and `(` is an error).
///   Anything else keeps its parentheses: `(-1)`, `(w + 1)`, a nested
///   juxtaposed call such as `(Time::now ())`, or an empty `()` (D298).
///
/// A parenthesised *callee* (`(self.on_click) event`,
/// `(env::get "HOST").expect(…)`) is never touched: its `Parens` is not
/// inside an `Arg`.
fn call_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the shape checks above.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        match node.kind {
            NodeKind::Arg => {
                // A touching argument list? The first token child is `(`
                // and nothing but whitespace/newline precedes it.
                let Some(&open) = children.iter().find(|&&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token
                        && text(&child.range) == "("
                }) else {
                    continue;
                };
                let open = tree.node(open);
                if open.range.start == 0 {
                    continue;
                }
                let before = &tree.source[..open.range.start];
                let touching = before
                    .chars()
                    .next_back()
                    .is_some_and(|c| c != ' ' && c != '\t' && c != '\n');
                if !touching {
                    continue;
                }
                // A method keeps its parentheses (D298); a free function
                // is rewritten. The parser opens the touching `Arg` inside
                // the callee `Path` or the `Member`.
                let parent = parent_of[id as usize];
                if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
                    continue;
                }
                let close = children.iter().rev().find(|&&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ")"
                });
                let Some(close) = close else { continue }; // unbalanced soup
                let close = tree.node(*close);
                // Empty contents (only trivia and the brackets)?
                let empty = children.iter().all(|&c| {
                    let child = tree.node(c);
                    matches!(child.kind, NodeKind::Trivia(_))
                        || (child.kind == NodeKind::Token
                            && (text(&child.range) == "(" || text(&child.range) == ")"))
                });
                if empty {
                    // `now()` → `now ()` (D298: a zero-argument call keeps
                    // `()`), but only when the callee ends in a name: a
                    // turbofish call keeps its touching `()`, as in
                    // `query::<(&mut Transform, &Velocity)>()`.
                    let ends_in_name = tree.source[..open.range.start]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_');
                    if ends_in_name {
                        edits.push((open.range.start, close.range.end, " ()"));
                    }
                } else {
                    // `log("hi")` → `log "hi"`; top-level commas become
                    // spaces (juxtaposed arguments, D169): a comma with a
                    // space or a line break beside it just goes away, a
                    // touching one becomes the separating space.
                    edits.push((open.range.start, open.range.end, " "));
                    for &c in &children {
                        let child = tree.node(c);
                        if child.kind == NodeKind::Token && text(&child.range) == "," {
                            let space_before = child.range.start > 0
                                && source[..child.range.start]
                                    .chars()
                                    .next_back()
                                    .is_some_and(|c| c == ' ' || c == '\t' || c == '\n');
                            let space_after = source[child.range.end..]
                                .chars()
                                .next()
                                .is_some_and(|c| c == ' ' || c == '\t' || c == '\n');
                            let replacement = if space_before || space_after { "" } else { " " };
                            edits.push((child.range.start, child.range.end, replacement));
                        }
                    }
                    edits.push((close.range.start, close.range.end, ""));
                }
            }
            NodeKind::Parens => {
                // A spaced argument's parentheses: `Parens` inside a `Path`
                // inside an `Arg`.
                let parent = parent_of[id as usize];
                if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
                    continue;
                }
                let grandparent = parent_of[parent as usize];
                if grandparent == u32::MAX || tree.node(grandparent).kind != NodeKind::Arg {
                    continue;
                }
                // The `(` and `)` tokens and the content between them.
                let children = tree.child_ids(id).to_vec();
                let open = children.iter().position(|&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == "("
                });
                let close = children.iter().rposition(|&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ")"
                });
                let (Some(open), Some(close)) = (open, close) else { continue };
                let open_node = tree.node(children[open]);
                let close_node = tree.node(children[close]);
                let content: Vec<u32> = children[open + 1..close]
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let child = tree.node(c);
                        !matches!(child.kind, NodeKind::Trivia(_))
                    })
                    .collect();
                // A single atom: a path or a literal. A `Path` counts only
                // when it starts with a name token and carries no struct
                // literal — a `Path` wrapping a `Closure`, an `IfStmt`, a
                // `MatchExpr` or a `StructLit` is not an atom (`(fun tasks
                // -> …)` and `(Db { handle })` keep their parentheses).
                // Anything else (Prefix, BinOp, a nested juxtaposed call)
                // keeps them too.
                let atom = content.len() == 1 && {
                    let child = tree.node(content[0]);
                    if child.kind == NodeKind::Path {
                        let mut first = None;
                        let mut has_struct_lit = false;
                        for &c in tree.child_ids(content[0]) {
                            let kind = tree.node(c).kind;
                            if matches!(kind, NodeKind::Trivia(_)) {
                                continue;
                            }
                            if first.is_none() {
                                first = Some(kind);
                            }
                            if kind == NodeKind::StructLit {
                                has_struct_lit = true;
                            }
                        }
                        first == Some(NodeKind::Token) && !has_struct_lit
                    } else if child.kind == NodeKind::Token {
                        let t = text(&child.range);
                        t.starts_with('"')
                            || t.starts_with('\'')
                            || t.starts_with(|c: char| c.is_ascii_digit())
                            || t.starts_with("b\"")
                            || t == "true"
                            || t == "false"
                    } else {
                        false
                    }
                };
                if !atom {
                    continue; // empty `()` (D298) or a non-atom argument
                }
                // The callee: the last `Path` sibling before the `Arg`.
                let arg_parent = parent_of[grandparent as usize];
                let arg_children = tree.child_ids(arg_parent).to_vec();
                let arg_index = arg_children
                    .iter()
                    .position(|&c| c == grandparent)
                    .unwrap_or(arg_children.len());
                let callee_id = arg_children[..arg_index]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&c| tree.node(c).kind == NodeKind::Path);
                let Some(callee_id) = callee_id else { continue };
                let callee = tree.node(callee_id);
                // Does the callee contain a method (a `Member`)? Then the
                // parentheses join to it; otherwise they come off.
                let mut member = false;
                let mut stack: Vec<u32> = vec![callee_id];
                while let Some(cid) = stack.pop() {
                    if tree.node(cid).kind == NodeKind::Member {
                        member = true;
                        break;
                    }
                    stack.extend(tree.child_ids(cid).iter().copied());
                }
                if member {
                    // Join: remove the gap between the callee and `(`.
                    let gap = &tree.source[callee.range.end..open_node.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((callee.range.end, open_node.range.start, ""));
                    }
                } else {
                    // Remove the parentheses: `serve (pool.share())` →
                    // `serve pool.share()`.
                    edits.push((open_node.range.start, open_node.range.end, ""));
                    edits.push((close_node.range.start, close_node.range.end, ""));
                }
            }
            _ => {}
        }
    }

    apply_edits(source, edits)
}

/// Task 15, session 17: a read-only borrow is not written at the call
/// (D256): `report order carrier`, `Response::json .Ok user`,
/// `apply_discount &mut order 10` — `&mut` is always written, and a written
/// `&` on a read-only argument is non-canonical. Every `Prefix` whose
/// operator token is `&`, whose next non-trivia token is not `mut`, and which
/// sits inside an argument (`Arg` node — the argument of a call, at any depth:
/// a juxtaposed argument, a parenthesised call's argument, or an expression
/// inside one) loses the `&` and the same-line whitespace-only gap between it
/// and the operand, so `f(&x)` becomes `f x`, never `f  x`. A comment or a
/// line break in the gap keeps its bytes (the rewrite would eat them). The
/// formatter cannot see types, but D256 makes the rule syntactic: a written
/// `&` at the call is a read-only borrow by definition — the mutable one is
/// written `&mut` — so every `&` inside an argument goes. A `&` that is not
/// inside an argument keeps its spelling: a binding's value (`let y = &x`),
/// a `&self` receiver (a `Receiver` node, not a `Prefix`), a `for`
/// collection, and a `match` scrutinee outside an argument.
fn call_borrow_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();

    // Walk with an "inside an argument" flag: the flag turns on at an `Arg`
    // node and stays on for its whole subtree, so a `&` Prefix anywhere
    // inside a call's argument is found, however deep the expression nests.
    let mut stack: Vec<(u32, bool)> = vec![(tree.root, false)];
    while let Some((id, in_arg)) = stack.pop() {
        let in_arg = in_arg || tree.node(id).kind == NodeKind::Arg;
        let children = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push((c, in_arg));
        }
        if !in_arg || tree.node(id).kind != NodeKind::Prefix {
            continue;
        }
        // The operator token must be `&`.
        let Some(op) = children.iter().copied().find(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "&"
        }) else {
            continue;
        };
        // The operand is the next non-trivia child; `mut` after the `&` is
        // the mutable borrow, which is always written (D256).
        let Some(operand) = children
            .iter()
            .copied()
            .skip_while(|&c| c != op)
            .skip(1)
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };
        if text(&tree.node(operand).range) == "mut" {
            continue;
        }
        // Drop the `&` and, when the gap between it and the operand is
        // whitespace-only (one line, no comment), the gap too. A comment or
        // a line break in the gap keeps its bytes. Note: the whitespace
        // between `&` and the operand is a Trivia child *inside* the
        // operand's node, so the operand's range starts at the whitespace —
        // the effective start is the operand's first non-trivia child's
        // start (`& order` must become `order`, never leave ` order`).
        let op_range = tree.node(op).range.clone();
        let operand_start = tree
            .child_ids(operand)
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .map(|c| tree.node(c).range.start)
            .unwrap_or(tree.node(operand).range.start);
        let mut end = op_range.end;
        if source[op_range.end..operand_start]
            .chars()
            .all(|c| c == ' ' || c == '\t')
        {
            end = operand_start;
        }
        edits.push((op_range.start, end, ""));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: `Box::new` around a recursive enum's payload is removed
/// (D278). A recursive enum writes its allocation once, in the
/// declaration: a payload declared `Box<Expr>` is built as
/// `.Add left right` with no `Box::new` (D77's amendment). The guard is
/// file-local, like `variant_path_removal`'s: the file must declare a
/// recursive enum — an `EnumItem` whose `EnumVariant` carries the tokens
/// `Box`, `<`, the enum's own name, `>` in a row (D182 payloads are flat
/// tokens inside the `EnumVariant`, no `Type` node) — and then every
/// `Box::new` call in the file loses its `Box::new`, because the
/// formatter cannot see which values are payloads (the D256 precedent:
/// the rule is syntactic). A comment or a line break in the gap between
/// `new` and the argument keeps the author's spelling (the rewrite would
/// eat it). // DESIGN-Q: once the file declares a recursive enum, does a
/// `Box::new` around a value that is *not* a payload (a std `Box` for
/// another type) keep its spelling? The formatter cannot see types, so
/// this pass removes every `Box::new` in the file; the D256 precedent (a
/// syntactic guard) is the basis.
/// The pass runs after `call_spacing` (so a touching
/// `Box::new(x)` is already the juxtaposed `Box::new x`) and after
/// `call_borrow_removal` (so `Box::new &x` is already `Box::new x`),
/// and before `atom_paren_removal`, so `Box::new (5)` becomes `(5)` and
/// then `5` (D210: parens around an atom go).
fn box_new_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    // Pass 1: does the file declare a recursive enum? An enum's name is
    // the token after the `enum` keyword; a variant is recursive when its
    // payload tokens hold `Box`, `<`, that name, `>` in a row.
    let mut recursive = false;
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::EnumItem {
            continue;
        }
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        let Some(&name_id) = tokens.get(1) else {
            continue;
        };
        let name = text(&tree.node(name_id).range).to_string();
        let mut vstack: Vec<u32> = vec![id];
        while let Some(vid) = vstack.pop() {
            let vchildren = tree.child_ids(vid).to_vec();
            vstack.extend(vchildren.iter().copied());
            if tree.node(vid).kind != NodeKind::EnumVariant {
                continue;
            }
            let vtokens: Vec<String> = vchildren
                .iter()
                .copied()
                .filter(|&c| tree.node(c).kind == NodeKind::Token)
                .map(|c| text(&tree.node(c).range).to_string())
                .collect();
            for window in vtokens.windows(4) {
                if window[0] == "Box"
                    && window[1] == "<"
                    && window[2] == name
                    && window[3] == ">"
                {
                    recursive = true;
                }
            }
        }
    }
    if !recursive {
        return source.to_string();
    }

    // Pass 2: every `Box::new` Path whose next non-trivia sibling is an
    // `Arg` loses the `Box::new` (and the whitespace-only gap before the
    // argument). The argument's effective start is its first non-trivia
    // child (session 17's lesson: the `Arg` range starts at its leading
    // trivia).
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Path {
            continue;
        }
        // Exactly the three tokens `Box`, `::`, `new` and no other
        // non-trivia child: a generics list or a member chain keeps the
        // author's spelling (the same guard as `variant_path_removal`).
        let sig: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if sig.len() != 3
            || !sig.iter().all(|&c| tree.node(c).kind == NodeKind::Token)
            || text(&tree.node(sig[0]).range) != "Box"
            || text(&tree.node(sig[1]).range) != "::"
            || text(&tree.node(sig[2]).range) != "new"
        {
            continue;
        }
        // The argument is the next non-trivia sibling of the Path.
        let parent = parent_of[id as usize];
        if parent == u32::MAX {
            continue;
        }
        let siblings = tree.child_ids(parent).to_vec();
        let Some(pos) = siblings.iter().position(|&c| c == id) else {
            continue;
        };
        let Some(arg) = siblings[pos + 1..]
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .filter(|&c| tree.node(c).kind == NodeKind::Arg)
        else {
            continue;
        };
        let Some(content) = tree
            .child_ids(arg)
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };
        let content_start = tree.node(content).range.start;
        // The gap between `new` and the argument is whitespace on one
        // line; a comment or a line break keeps the author's spelling.
        let gap = &source[tree.node(sig[2]).range.end..content_start];
        if !gap.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        edits.push((tree.node(id).range.start, content_start, ""));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: parentheses around an atom are removed (D210: "parentheses
/// around an atom" is `non-canonical`): `let n = (42)` becomes
/// `let n = 42`, `(a.b)` becomes `a.b` and `(pool.share())` becomes
/// `pool.share()`. Task 15, session 10.
///
/// The atom shape is the one `call_spacing` already owns for a
/// parenthesised argument: a single non-trivia child that is a `Path`
/// starting with a name token and carrying no struct literal, or a
/// literal token. A juxtaposed call inside the parens (`(foo x)`,
/// `(Time::now ())`) has two children — the callee `Path` and its `Arg` —
/// so it keeps them, as does every non-atom (`(-1)`, `(w + 1)`), empty
/// `()` (D298) and `(+)`.
///
/// Callee position keeps the parens too (D210: `(self.on_click) event`
/// calls the closure in the field, and without the parens the dot would
/// bind `on_click` as a method call). The guard is syntactic: the
/// `Parens` sits inside a `Path` whose siblings include an `Arg` (the
/// juxtaposed argument). The two gaps around the atom must hold only
/// whitespace, so a comment inside the parens keeps them (the deletion
/// would eat the comment).
fn atom_paren_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the callee-position guard.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Parens {
            continue;
        }
        let open = children.iter().position(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let close = children.iter().rposition(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let (Some(open), Some(close)) = (open, close) else {
            continue;
        };
        let open_node = tree.node(children[open]);
        let close_node = tree.node(children[close]);
        let content: Vec<u32> = children[open + 1..close]
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if content.len() != 1 {
            continue;
        }
        let atom = content[0];
        let child = tree.node(atom);
        // The atom check: a `Path` starting with a name token and no
        // struct literal, or a literal token (the same predicate
        // `call_spacing` applies to a parenthesised argument).
        let is_atom = if child.kind == NodeKind::Path {
            let mut first = None;
            let mut has_struct_lit = false;
            for &c in tree.child_ids(atom) {
                let kind = tree.node(c).kind;
                if matches!(kind, NodeKind::Trivia(_)) {
                    continue;
                }
                if first.is_none() {
                    first = Some(kind);
                }
                if kind == NodeKind::StructLit {
                    has_struct_lit = true;
                }
            }
            first == Some(NodeKind::Token) && !has_struct_lit
        } else if child.kind == NodeKind::Token {
            let t = text(&child.range);
            t.starts_with('"')
                || t.starts_with('\'')
                || t.starts_with(|c: char| c.is_ascii_digit())
                || t.starts_with("b\"")
                || t == "true"
                || t == "false"
        } else {
            false
        };
        if !is_atom {
            continue;
        }
        // Callee position keeps the parens: a `Path` that holds the
        // `Parens` has a sibling `Arg` (D210's `(self.on_click) event` —
        // the parser wraps the parens in a `Path`, and the juxtaposed
        // argument is a sibling of that wrapper). The `Parens` itself may
        // also sit beside an `Arg` when its parent is not a `Path`.
        let parent = parent_of[id as usize];
        let has_arg_sibling = |node: u32| {
            let p = parent_of[node as usize];
            p != u32::MAX
                && tree
                    .child_ids(p)
                    .iter()
                    .any(|&c| c != node && tree.node(c).kind == NodeKind::Arg)
        };
        if (parent != u32::MAX && tree.node(parent).kind == NodeKind::Path
            && has_arg_sibling(parent))
            || has_arg_sibling(id)
        {
            continue;
        }
        // Whitespace-only gaps around the atom: a comment in either gap
        // keeps the parens (the deletion would eat the comment).
        let atom_node = tree.node(atom);
        let left = &tree.source[open_node.range.end..atom_node.range.start];
        let right = &tree.source[atom_node.range.end..close_node.range.start];
        let whitespace = |s: &str| s.chars().all(|c| c == ' ' || c == '\t' || c == '\n');
        if !whitespace(left) || !whitespace(right) {
            continue;
        }
        edits.push((open_node.range.start, atom_node.range.start, ""));
        edits.push((atom_node.range.end, close_node.range.end, ""));
    }

    apply_edits(source, edits)
}

/// Pass 0: canonical pipe spellings (D138, D149, D177).
///
/// A pipe is canonical from two levels of nesting: a call whose first
/// argument is a call whose first argument is a call —
/// `render (summarise (parse_rows text))` — is written as the pipe
/// `text |> parse_rows |> summarise |> render`, and a pipe of one or two
/// steps becomes the plain call it desugars to (`text |> parse_rows` →
/// `parse_rows text`, `prices |> sum_all |> round_to 2` →
/// `round_to (sum_all prices) 2`). Variant constructors and zero-argument
/// calls don't count as levels, so `max (abs delta) limit` and
/// `.Shipped (Time::now ())` stay calls; a pipe of three steps or more
/// (`path |> try fs::read |> parse_rows |> summarise`) is already canonical.
///
/// The tree shapes of a call after `call_spacing` (which runs first):
/// a juxtaposed call is a `Path` callee plus sibling `Arg`s; a spaced
/// argument group is `Arg > Path > Parens` (the `Path` is a wrapper);
/// a touching argument list is `Path > Arg` holding the `(`…`)` tokens
/// and the inner `Arg`s (method calls). `call_of` resolves those to a
/// (callee, argument contents) pair; `content_text` emits one component's
/// source text.
///
/// Guards: a pipe is a run of consecutive sibling `|>` `BinOp`s, and a
/// step must be exactly a `Path` callee plus `Arg`s — a `try` or `await`
/// step (`x |> try fs::read`) is left alone, and so is a pipe whose head is
/// not a single atom (`base + fee |> with_tax` keeps its pipe: moving the
/// head into a juxtaposed call would change what the call binds). A
/// nested rewrite is skipped when the callee is itself a pipe step
/// (`z |> render (…)`: the pipe value becomes render's first argument, so
/// the nesting is not in the first-argument chain). A comment anywhere in
/// the rewritten span keeps the spelling — the rewrite would eat it. A
/// dotted callee like `order.render (…)` is rewritten even when the dot
/// is a method: "no pipe into a method" (D223) is a type question the
/// formatter cannot answer. // DESIGN-Q: does a dotted pipe-step callee
/// stay a call when the method resolves?
fn pipe_canonicalization(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    /// The non-trivia children of a node.
    fn content_nodes(tree: &crate::tree::Tree, id: u32) -> Vec<u32> {
        tree.child_ids(id)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect()
    }

    /// One component's source text, without its leading trivia.
    fn content_text(tree: &crate::tree::Tree, node: u32) -> String {
        tree.source[tree.node(node).range.clone()].trim().to_string()
    }

    /// The start of a node's content: a node's range opens with its
    /// leading trivia, so an edit that starts at `range.start` would eat
    /// the gap before it. The first token descendant's start is the fix.
    fn content_start(tree: &crate::tree::Tree, node: u32) -> usize {
        let mut stack: Vec<u32> = vec![node];
        while let Some(cur) = stack.pop() {
            let node = tree.node(cur);
            if node.kind == NodeKind::Token {
                return node.range.start;
            }
            stack.extend(tree.child_ids(cur).iter().rev().copied());
        }
        tree.node(node).range.start
    }

    /// The effective content of an argument node: a `Path > Parens`
    /// wrapper resolves to the `Parens`, everything else resolves to its
    /// single content node (a bare `Path` for a juxtaposed atom).
    fn arg_effective(tree: &crate::tree::Tree, arg: u32) -> u32 {
        let nts = content_nodes(tree, arg);
        if nts.len() == 1 {
            let only = nts[0];
            if tree.node(only).kind == NodeKind::Path {
                let inner = content_nodes(tree, only);
                if inner.len() == 1 && tree.node(inner[0]).kind == NodeKind::Parens {
                    return inner[0];
                }
            }
            return only;
        }
        arg
    }

    /// A call resolves to `(callee, argument contents)`:
    /// - juxtaposed — a `Path` callee with one or more `Arg` siblings;
    /// - touching — a `Path` with a single trailing `Arg` holding a
    ///   `(`…`)` list (a method call, D145);
    /// after unwrapping `Parens` / `Path > Parens` wrappers. The returned
    /// argument contents are `arg_effective` results, so they feed both
    /// `content_text` and the next `call_of`.
    fn call_of(tree: &crate::tree::Tree, node: u32) -> Option<(u32, Vec<u32>)> {
        // Follow the wrappers down to the call's content.
        let mut cur = node;
        loop {
            let nts = content_nodes(tree, cur);
            if nts.len() == 1 {
                let only = nts[0];
                if tree.node(only).kind == NodeKind::Parens {
                    cur = only;
                    continue;
                }
                if tree.node(only).kind == NodeKind::Path {
                    let inner = content_nodes(tree, only);
                    if inner.len() == 1 && tree.node(inner[0]).kind == NodeKind::Parens {
                        cur = only;
                        continue;
                    }
                }
            }
            break;
        }
        let all = content_nodes(tree, cur);
        // A parenthesised group opens and closes with bracket tokens;
        // the call inside follows the `(`.
        let nts: &[u32] = match (all.first(), all.last()) {
            (Some(&f), Some(&l))
                if tree.node(f).kind == NodeKind::Token
                    && &tree.source[tree.node(f).range.clone()] == "("
                    && tree.node(l).kind == NodeKind::Token
                    && &tree.source[tree.node(l).range.clone()] == ")" =>
            {
                &all[1..all.len() - 1]
            }
            _ => &all[..],
        };
        if nts.first().map(|&c| tree.node(c).kind) != Some(NodeKind::Path) {
            return None;
        }
        // Juxtaposed: the callee Path plus argument siblings.
        if nts.len() >= 2
            && nts[1..]
                .iter()
                .all(|&c| tree.node(c).kind == NodeKind::Arg)
        {
            if !is_name_callee(tree, nts[0]) {
                return None;
            }
            let args = nts[1..].iter().map(|&a| arg_effective(tree, a)).collect();
            return Some((nts[0], args));
        }
        // Touching: the callee Path's own trailing `Arg` holds `(`…`)`.
        if nts.len() == 1 {
            let path = nts[0];
            let kids = content_nodes(tree, path);
            let arg = kids.iter().position(|&c| tree.node(c).kind == NodeKind::Arg)?;
            if arg == 0
                || !kids[..arg]
                    .iter()
                    .all(|&c| tree.node(c).kind == NodeKind::Token)
            {
                return None;
            }
            let inner = content_nodes(tree, kids[arg]);
            if inner.len() < 3 {
                return None; // `()` — a zero-argument call is not a level
            }
            let args = inner[1..inner.len() - 1]
                .iter()
                .copied()
                .filter(|&c| tree.node(c).kind == NodeKind::Arg)
                .map(|a| arg_effective(tree, a))
                .collect::<Vec<_>>();
            if args.is_empty() {
                return None;
            }
            return Some((path, args));
        }
        None
    }

    /// A callee must start with a name token: a literal callee (`1.0 2.0`)
    /// is a juxtaposed argument chain, not a call.
    fn is_name_callee(tree: &crate::tree::Tree, callee: u32) -> bool {
        content_nodes(tree, callee)
            .first()
            .map(|&c| {
                tree.node(c).kind == NodeKind::Token
                    && tree
                        .source[tree.node(c).range.clone()]
                        .starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
            })
            .unwrap_or(false)
    }

    /// A pipe step: a `BinOp` whose operator token is `|>`, holding
    /// exactly a `Path` callee and zero or more `Arg`s (no `try`/`await`).
    fn pipe_step(tree: &crate::tree::Tree, node: u32) -> Option<(u32, Vec<u32>)> {
        let kids = content_nodes(tree, node);
        let op = kids.first()?;
        if tree.node(*op).kind != NodeKind::Token
            || &tree.source[tree.node(*op).range.clone()] != "|>"
        {
            return None;
        }
        let rest = &kids[1..];
        if rest.is_empty() || tree.node(rest[0]).kind != NodeKind::Path {
            return None;
        }
        // `x |> try f`: the `try` belongs to the step (D342).
        if content_nodes(tree, rest[0]).iter().any(|&c| matches!(tree.node(c).kind, NodeKind::Try | NodeKind::Await)) {
            return None;
        }
        if !rest[1..]
            .iter()
            .all(|&c| tree.node(c).kind == NodeKind::Arg)
        {
            return None;
        }
        let args = rest[1..].iter().map(|&a| arg_effective(tree, a)).collect();
        Some((rest[0], args))
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    // --- Direction 1: nested calls become pipes (D177). ---
    // Every `Arg` whose previous non-trivia sibling is a `Path` is a call's
    // first argument; walk the first-argument chain down to the head.
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        for (index, child) in children.iter().enumerate() {
            if tree.node(*child).kind != NodeKind::Arg {
                continue;
            }
            // The callee: the previous non-trivia sibling, a `Path`.
            let callee = children[..index]
                .iter()
                .rev()
                .find(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
            let Some(&callee) = callee else { continue };
            if tree.node(callee).kind != NodeKind::Path {
                continue;
            }
            // A pipe step keeps its spelling: `z |> render (…)` puts the
            // pipe value in front, so the nesting is not in the chain.
            let parent = id;
            if tree.node(parent).kind == NodeKind::BinOp {
                let kids = content_nodes(tree, parent);
                if kids.first().map(|&c| tree.node(c).kind == NodeKind::Token
                    && &tree.source[tree.node(c).range.clone()] == "|>")
                    == Some(true)
                {
                    continue;
                }
            }
            // The pipe fires only on the group form: the call's first
            // argument is a parenthesised group. A juxtaposed chain (`f a
            // b`, which parses as `f (a b)`) is not a nested call — it is
            // one call whose arguments happen to be calls. A chain whose
            // first element is the group (`render (…) limit`) is the group
            // call with further arguments; they follow the pipe.
            let eff = arg_effective(tree, *child);
            let group: u32;
            let mut inner_extras: Vec<u32> = Vec::new();
            if tree.node(eff).kind == NodeKind::Parens {
                group = eff;
            } else {
                let content = content_nodes(tree, eff);
                let Some(&first) = content.first() else { continue };
                let g = arg_effective(tree, first);
                if tree.node(g).kind != NodeKind::Parens {
                    continue;
                }
                if !content[1..]
                    .iter()
                    .all(|&c| tree.node(c).kind == NodeKind::Arg)
                {
                    continue;
                }
                group = g;
                inner_extras = content[1..].to_vec();
            }
            if !is_name_callee(tree, callee) {
                continue;
            }
            // The chain: level 1 is the first argument's call, level 2 the
            // next, and so on until the content is no longer a call — that
            // content is the pipe's head.
            let mut levels: Vec<(u32, Vec<u32>)> = Vec::new();
            let mut next = group;
            let mut head = None;
            for _ in 0..16 {
                let Some((callee_i, args)) = call_of(tree, next) else { break };
                levels.push((callee_i, args[1..].to_vec()));
                let Some(&first) = args.first() else { break };
                // The next level must be a parenthesised group: a bare
                // argument is the pipe's head, not a callee. Juxtaposed
                // arguments are flat (D145): `ask primary question`
                // passes both to `ask`, so `primary` is not a call.
                if tree.node(first).kind != NodeKind::Parens {
                    head = Some(first);
                    break;
                }
                next = first;
                head = Some(first);
            }
            let (Some(head), true) = (head, levels.len() >= 2) else { continue };
            // C0's remaining arguments follow the outermost step; a comma
            // or a closer ends them (they belong to an enclosing group).
            let mut extras: Vec<u32> = inner_extras;
            for &c in &children[index + 1..] {
                match tree.node(c).kind {
                    NodeKind::Arg => extras.push(arg_effective(tree, c)),
                    NodeKind::Token => {
                        let t = &tree.source[tree.node(c).range.clone()];
                        if t == "," || t == ")" || t == "]" || t == "}" {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let span_start = content_start(tree, callee);
            let last = extras.last().copied().unwrap_or(*child);
            let span_end = tree.node(last).range.end;
            let span = &tree.source[span_start..span_end];
            if span.contains("//") || span.contains("/*") {
                continue;
            }
            // A tighter-binding operator in front of the call (arithmetic)
            // needs the pipe parenthesised: `a + render (…)` must not
            // become `a + text |> …`, where `+` would bind the pipe's
            // head. The operator is the sibling before the callee.
            let mut prev = children[..index]
                .iter()
                .rev()
                .filter(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
            prev.next(); // the callee itself
            let needs_parens = prev
                .next()
                .map(|&c| {
                    let node = tree.node(c);
                    node.kind == NodeKind::Token
                        && matches!(
                            &tree.source[node.range.clone()],
                            "*" | "/" | "%" | "+%" | "-%" | "+" | "-" | "<<" | ">>" | "^"
                        )
                })
                .unwrap_or(false);
            let mut out = String::new();
            if needs_parens {
                out.push('(');
            }
            out.push_str(&content_text(tree, head));
            for (callee_i, step_extras) in levels.iter().rev() {
                out.push_str(" |> ");
                out.push_str(&content_text(tree, *callee_i));
                for e in step_extras {
                    out.push(' ');
                    out.push_str(&content_text(tree, *e));
                }
            }
            out.push_str(" |> ");
            out.push_str(&content_text(tree, callee));
            for e in &extras {
                out.push(' ');
                out.push_str(&content_text(tree, *e));
            }
            if needs_parens {
                out.push(')');
            }
            edits.push((span_start, span_end, out));
        }
    }

    // --- Direction 2: pipes of one or two steps become plain calls. ---
    // A pipe is a run of consecutive sibling `|>` `BinOp`s; the head is
    // the sibling in front of the run.
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let kids = content_nodes(tree, id);
        let is_pipe = |&c: &u32| {
            tree.node(c).kind == NodeKind::BinOp
                && content_nodes(tree, c)
                    .first()
                    .map(|&op| tree.node(op).kind == NodeKind::Token
                        && &tree.source[tree.node(op).range.clone()] == "|>")
                    == Some(true)
        };
        let mut start = 0;
        while start < kids.len() {
            if !is_pipe(&kids[start]) {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < kids.len() && is_pipe(&kids[end]) {
                end += 1;
            }
            let run = &kids[start..end];
            let run_start = start;
            start = end;
            if run.len() > 2 {
                continue; // three steps or more: the pipe is canonical
            }
            // The head: the expression in front of the run. A head that
            // carries arguments of its own (`f (…) |> p`) is the base
            // `Path` (or literal) with its `Arg`s behind it; the walk
            // below finds the base, and the arguments are part of the head
            // so the rewrite must not drop them.
            let mut head_idx = run_start;
            while head_idx > 0 && tree.node(kids[head_idx - 1]).kind == NodeKind::Arg {
                head_idx -= 1;
            }
            if head_idx == 0 {
                continue; // the run is the whole expression — no head
            }
            let &head = &kids[head_idx - 1];
            let between = &kids[head_idx..run_start];
            let head_ok = match tree.node(head).kind {
                NodeKind::Path => true,
                NodeKind::Token => {
                    let t = content_text(tree, head);
                    t.starts_with(|c: char| c.is_ascii_digit() || c == '\'' || c == '"')
                }
                _ => false,
            };
            // `try f x |> g`: moving the head would need parentheses.
            let head_ok = head_ok && !content_nodes(tree, head).iter().any(|&c| matches!(tree.node(c).kind, NodeKind::Try | NodeKind::Await));
            if !head_ok {
                continue;
            }
            // The head's source, arguments included.
            let head_end = between
                .last()
                .map(|&c| tree.node(c).range.end)
                .unwrap_or_else(|| tree.node(head).range.end);
            let head_text = &tree.source[content_start(tree, head)..head_end];
            let head_has_args = !between.is_empty();
            // Every step must be a plain callee plus arguments.
            let steps: Option<Vec<(u32, Vec<u32>)>> = run
                .iter()
                .map(|&c| pipe_step(tree, c))
                .collect();
            let Some(steps) = steps else { continue };
            let span_start = content_start(tree, head);
            let span_end = tree.node(*run.last().unwrap()).range.end;
            let span = &tree.source[span_start..span_end];
            if span.contains("//") || span.contains("/*") {
                continue;
            }
            let out = if steps.len() == 1 {
                // `x |> f a` means `f x a` (D149). A head with arguments
                // of its own is parenthesised: `f (…) |> p a` becomes
                // `p (f (…)) a`, not `p f (…) a`, where the arguments
                // would nest into the head instead of the pipe's callee.
                let (callee, extras) = &steps[0];
                let mut out = content_text(tree, *callee);
                out.push(' ');
                if head_has_args {
                    out.push('(');
                    out.push_str(head_text);
                    out.push(')');
                } else {
                    out.push_str(head_text);
                }
                for e in extras {
                    out.push(' ');
                    out.push_str(&content_text(tree, *e));
                }
                out
            } else {
                // `x |> f |> g` becomes `g (f x)`.
                let (callee_inner, extras_inner) = &steps[0];
                let (callee_outer, extras_outer) = &steps[1];
                let mut out = content_text(tree, *callee_outer);
                out.push_str(" (");
                out.push_str(&content_text(tree, *callee_inner));
                out.push(' ');
                out.push_str(head_text);
                for e in extras_inner {
                    out.push(' ');
                    out.push_str(&content_text(tree, *e));
                }
                out.push(')');
                for e in extras_outer {
                    out.push(' ');
                    out.push_str(&content_text(tree, *e));
                }
                out
            };
            edits.push((span_start, span_end, out));
        }
    }

    apply_edits(source, edits)
}

/// Pass 0: `.iter()` removal (D264, D80/D275). Collections offer every
/// iterator method directly, so `.iter()` before them is
/// non-canonical — `orders.iter().map(f)` becomes `orders.map(f)` — and
/// `for … in` already borrows its place, so `.iter()` before a `for`
/// collection comes off too: `for x in xs.iter()` becomes `for x in xs`.
///
/// The method-call shape carries both cases: a `Member` node holds the
/// `.` and the name token, and a touching `()` opens an `Arg` inside that
/// `Member`. The pass removes the whole `.iter()` when
/// - the next token after the `()` is a `.` (the chain continues with an
///   iterator method, D264), or
/// - the `.iter()` call is the last element of a `Path` that is a direct
///   child of a `ForStmt` (the `for`'s collection, D80/D275).
///
/// A bare `xs.iter()` bound to a name or used as a value elsewhere stays
/// as the author wrote it: the docs only spell the two removals above
/// (D264: "writing `.iter()` before them is non-canonical"; D80/D275 list
/// `for`). `.iter_mut()` before `for` is its own rewrite below; `.into_iter()`
/// before `for` is still unowned (D275 implies `move place`, since a call
/// result is consumed and `move place` consumes — the docs' machine-rewrite
/// list only names `iter`/`iter_mut`, so it waits for its session).
fn iter_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the `for`-collection shape check.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        // The member's tokens: `.` then the name `iter`.
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != "iter"
        {
            continue;
        }
        // The empty `()` argument list inside the member.
        let Some(&arg) = children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) else {
            continue;
        };
        let arg_children = tree.child_ids(arg).to_vec();
        let has_open = arg_children.iter().any(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let only_parens = arg_children.iter().all(|&c| {
            let child = tree.node(c);
            matches!(child.kind, NodeKind::Trivia(_))
                || (child.kind == NodeKind::Token
                    && (text(&child.range) == "(" || text(&child.range) == ")"))
        });
        if !has_open || !only_parens {
            continue;
        }
        let close = arg_children.iter().rev().find(|&&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let Some(close) = close else { continue }; // unbalanced soup
        let close = tree.node(*close);

        // Case 1: the chain continues with an iterator method — the next
        // token after the `()` is a `.` (chains may cross lines).
        let chain_continues = source[close.range.end..]
            .chars()
            .find(|c| !c.is_whitespace())
            == Some('.');

        // Case 2: the `.iter()` call is the whole `for` collection — the
        // member is the last non-trivia child of its `Path`, and that
        // `Path` is a direct child of a `ForStmt`.
        let mut for_collection = false;
        let parent = parent_of[id as usize];
        if parent != u32::MAX && tree.node(parent).kind == NodeKind::Path {
            let last = tree
                .child_ids(parent)
                .iter()
                .copied()
                .rev()
                .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
            for_collection = last == Some(id)
                && parent_of[parent as usize] != u32::MAX
                && tree.node(parent_of[parent as usize]).kind == NodeKind::ForStmt;
        }

        if chain_continues || for_collection {
            edits.push((tree.node(tokens[0]).range.start, close.range.end, ""));
        }
    }

    apply_edits(source, edits)
}

/// Task 15, session 3: `.iter_mut()` before a `for` collection (D275).
///
/// `for x in xs` borrows the place, `for x in &mut xs` borrows it mutably,
/// so `.iter_mut()` before a `for` collection becomes `&mut place`:
/// `for item in items.iter_mut()` → `for item in &mut items`. The pass
/// removes the whole `.iter_mut()` (the `.` token, the name token and the
/// empty `()` argument list — the same shape `iter_removal` checks) and
/// inserts `&mut ` touching the place's first token, so `&mut cart.items`
/// keeps one touching spelling.
///
/// Only the `for`-collection spelling is canonical: the docs' machine list
/// says "`.iter_mut()` before `for` becomes `&mut place`" and gives no
/// chain case (unlike `.iter()`, D264), so `xs.iter_mut().map(f)` and a
/// bare `xs.iter_mut()` keep their spelling.
fn iter_mut_removal(source: &str) -> String {
    member_call_removal(source, "iter_mut", "&mut ")
}

/// Task 15, session 7: `.into_iter()` before a `for` collection (D275).
///
/// `move place` consumes the place, so `.into_iter()` before a `for`
/// collection becomes `move place`: `for item in orders.into_iter()` →
/// `for item in move orders`. Same shape and the same `for`-only
/// restriction as `iter_mut_removal` — the machine list gives `.into_iter()`
/// only the `for` case, so `orders.into_iter().map(f)` and a bare
/// `orders.into_iter()` keep their spelling.
fn into_iter_removal(source: &str) -> String {
    member_call_removal(source, "into_iter", "move ")
}

/// The shared walk for the two `for`-collection member removals (D275): a
/// `Member` named `method` whose only argument is an empty `()` and which is
/// the last non-trivia child of a `Path` that is a direct child of a
/// `ForStmt` gets the `.method()` removed and `insert` put touching the
/// place's first token.
fn member_call_removal(source: &str, method: &str, insert: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != method
        {
            continue;
        }
        let Some(&arg) = children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) else {
            continue;
        };
        let arg_children = tree.child_ids(arg).to_vec();
        let has_open = arg_children.iter().any(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let only_parens = arg_children.iter().all(|&c| {
            let child = tree.node(c);
            matches!(child.kind, NodeKind::Trivia(_))
                || (child.kind == NodeKind::Token
                    && (text(&child.range) == "(" || text(&child.range) == ")"))
        });
        if !has_open || !only_parens {
            continue;
        }
        let close = arg_children.iter().rev().find(|&&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let Some(close) = close else { continue }; // unbalanced soup
        let close = tree.node(*close);

        // The member is the last non-trivia child of a `Path` that is a
        // direct child of a `ForStmt` (the `for`'s collection, D275).
        let parent = parent_of_node(tree, id);
        if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
            continue;
        }
        let path_children = tree.child_ids(parent).to_vec();
        let last = path_children
            .iter()
            .copied()
            .rev()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
        let grandparent = parent_of_node(tree, parent);
        let is_for_collection = last == Some(id)
            && grandparent != u32::MAX
            && tree.node(grandparent).kind == NodeKind::ForStmt;
        if !is_for_collection {
            continue;
        }

        // The place's first token: the insert point for `insert`.
        let Some(&place) = path_children.iter().find(|&&c| tree.node(c).kind == NodeKind::Token)
        else {
            continue; // no real tokens (soup)
        };
        let place_start = tree.node(place).range.start;

        edits.push((place_start, place_start, insert));
        edits.push((tree.node(tokens[0]).range.start, close.range.end, ""));
    }

    apply_edits(source, edits)
}

/// The parent node id of `node` (a fresh walk; both removal passes use it).
fn parent_of_node(tree: &crate::tree::Tree, node: u32) -> u32 {
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if id == node && parent != u32::MAX {
            return parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }
    u32::MAX
}

/// Task 15, session 2: `unless` removal (D38). `unless` is not a keyword;
/// `if !` is the one way to negate, so every ident `unless` becomes `if !`.
/// A `.unless` member access (the token after a `.`) is a name, not the
/// removed construct, and stays. The rewrite is a token-range edit, so it
/// works on broken code too; the original gap between `unless` and its
/// condition is kept, giving `if !cond` when the author wrote `unless cond`.
fn unless_removal(source: &str) -> String {
    let lexed = lex(source);
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    for (index, token) in lexed.tokens.iter().enumerate() {
        if token.kind != TokenKind::Ident
            || source[token.range.clone()] != *"unless"
            || token.multiline
        {
            continue;
        }
        // `foo.unless` is a member access (a field named `unless`).
        if index > 0 && lexed.tokens[index - 1].kind == TokenKind::Punct(Punct::Dot) {
            continue;
        }
        // `if !` touches its operand: a plain-whitespace gap on the same
        // line between `unless` and the condition is consumed by the
        // rewrite (`if !open`, never `if ! open`).
        let mut end = token.range.end;
        if let Some(next) = lexed.tokens.get(index + 1) {
            if next.line == token.line && !next.multiline {
                let gap = &source[token.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    end = next.range.start;
                }
            }
        }
        edits.push((token.range.start, end, "if !"));
    }
    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 4: `match &x` becomes `match x` (D275/D78). A place
/// after `match` is borrowed, so the shared borrow `&` is redundant; `&mut`
/// (the mutable borrow) and `move` (the consume) are the canonical spellings
/// and stay. When the first non-trivia child after the `match` token of a
/// `MatchExpr` is a `Prefix` whose operator token is `&` not followed by
/// `mut`, the `&` token and the same-line gap between it and the operand are
/// removed (`match &x` becomes `match x`, never `match  x`). A nested
/// `&&x` loses its outer `&` in this pass and its inner one in the next
/// format round, so the result is idempotent. The rewrite is a token-range
/// edit, so it works on broken code too.
fn match_borrow_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::MatchExpr {
            continue;
        }
        // The scrutinee: the first non-trivia child after the `match` token.
        let mut seen_match = false;
        let mut scrutinee = None;
        for &c in &children {
            let child = tree.node(c);
            if child.kind == NodeKind::Token {
                if text(&child.range) == "match" {
                    seen_match = true;
                } else if seen_match {
                    break;
                }
            } else if seen_match && !matches!(child.kind, NodeKind::Trivia(_)) {
                scrutinee = Some(c);
                break;
            }
        }
        let Some(scrutinee) = scrutinee else { continue };
        if tree.node(scrutinee).kind != NodeKind::Prefix {
            continue; // no `&` at all (`match x`, `match move x`, …)
        }
        let pre_children = tree.child_ids(scrutinee).to_vec();
        let Some(amp_idx) = pre_children
            .iter()
            .position(|&c| {
                let child = tree.node(c);
                child.kind == NodeKind::Token && text(&child.range) == "&"
            })
        else {
            continue; // a `*`, `-` or `!` prefix, not a borrow
        };
        // `&mut place` borrows the place mutably (D275): the `mut` stays.
        let mut_kept = pre_children
            .iter()
            .skip(amp_idx + 1)
            .find_map(|&c| {
                let child = tree.node(c);
                if matches!(child.kind, NodeKind::Trivia(_)) {
                    None
                } else if child.kind == NodeKind::Token && text(&child.range) == "mut" {
                    Some(true)
                } else {
                    Some(false)
                }
            })
            .unwrap_or(false);
        if mut_kept {
            continue;
        }
        // Remove the `&` and the same-line gap between it and the operand,
        // keeping the gap between `match` and `&` (which becomes the one
        // space before the operand).
        let operand = pre_children
            .iter()
            .skip(amp_idx + 1)
            .find(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .copied();
        let amp = pre_children[amp_idx];
        let mut end = tree.node(amp).range.end;
        if let Some(operand) = operand {
            let gap = &tree.source[tree.node(amp).range.end..tree.node(operand).range.start];
            if gap.chars().all(|c| c == ' ' || c == '\t') {
                end = tree.node(operand).range.start;
            }
        }
        edits.push((tree.node(amp).range.start, end, ""));
    }
    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 14: the closure rewrites (D183 and D185).
///
/// D183: a closure whose whole body matches on its one parameter is
/// written `function` — `fun slot -> match slot with` → `function`, with
/// the arms following indented below it (the indentation pass owns their
/// width; `function` opens a block, D204). The scrutinee must be the
/// parameter itself (compared by token text, so a tuple or struct pattern
/// matches too, D186), the match must be the closure's whole body, and the
/// first arm must start on its own line — the docs' canonical example is
/// one arm per line, and `function` opens its block on the break. A
/// `move fun` / `async fun` wraps this Closure in an outer one whose first
/// token is `move` / `async`, so the outer is skipped and the inner still
/// rewrites — `move function` / `async function`; no doc example spells
/// those, so that is the simplest reading.
///
/// D185: a closure that only applies an operator to its two parameters
/// becomes the operator reference — `fun a b -> a + b` → `(+)`. The body
/// must be exactly `param1 <op> param2`: the operands are the parameters
/// themselves, in parameter order. A swapped pair (`fun a b -> b - a`)
/// keeps its spelling — `(−)` takes its arguments in order and there is no
/// currying to flip them (D145); a one-operand closure (`fun x -> x + 1`)
/// is not a single operator application either.
///
/// A comment inside the rewritten span keeps the author's spelling (the
/// rewrite would eat it). The rewrite is idempotent: the result holds no
/// `fun … -> match …` or `fun a b -> a <op> b` closure.
///
/// DESIGN-Q: no doc example spells `move function` / `async function`, so
/// the inner closure of a `move fun` / `async fun` rewrites anyway.
/// DESIGN-Q: a swapped pair (`fun a b -> b - a`) keeps its spelling —
/// `(−)` takes its arguments in order — but the docs' "only applies an
/// operator" could mean it too.
fn closure_canonicalization(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| tree.source[r.clone()].to_string();

    // The concatenation of every token text below `node`, trivia-free —
    // the comparison of a parameter against its scrutinee/operands.
    let token_text = |node: u32| -> String {
        let mut out = String::new();
        let mut stack = vec![node];
        while let Some(id) = stack.pop() {
            let child = tree.node(id);
            if child.kind == NodeKind::Token {
                out.push_str(&tree.source[child.range.clone()]);
            }
            for &c in tree.child_ids(id) {
                stack.push(c);
            }
        }
        out
    };

    let real_children = |id: u32| -> Vec<u32> {
        tree.child_ids(id)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect()
    };

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Closure {
            continue;
        }
        let real = real_children(id);
        // The first token must be `fun`: `function` is already canonical,
        // and `move fun` / `async fun` wrap this Closure in an outer one
        // (whose own walk skips it on the `move` / `async` token).
        let Some(&first) = real.first() else { continue };
        let first_node = tree.node(first);
        if first_node.kind != NodeKind::Token || text(&first_node.range) != "fun" {
            continue;
        }
        // The `->` token splits the parameters from the body.
        let Some(arrow_at) = real.iter().position(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "->"
        }) else {
            continue;
        };
        let params = &real[1..arrow_at];
        let body = &real[arrow_at + 1..];

        // D183: `function`.
        if params.len() == 1
            && matches!(tree.node(params[0]).kind, NodeKind::Param | NodeKind::Params)
            && body.len() == 1
        {
            let body_node = body[0];
            let match_node = match tree.node(body_node).kind {
                NodeKind::MatchExpr => Some(body_node),
                // The parser wraps every atom in a `Path`.
                NodeKind::Path => {
                    let inner = real_children(body_node);
                    if inner.len() == 1 && tree.node(inner[0]).kind == NodeKind::MatchExpr {
                        Some(inner[0])
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(match_node) = match_node else { continue };
            let match_children = real_children(match_node);
            // `match` token, one scrutinee, `with` token, one Block.
            let m0 = tree.node(match_children[0]);
            if m0.kind != NodeKind::Token || text(&m0.range) != "match" {
                continue;
            }
            let Some(with_at) = match_children.iter().position(|&c| {
                let child = tree.node(c);
                child.kind == NodeKind::Token && text(&child.range) == "with"
            }) else {
                continue;
            };
            if with_at < 2 { continue; }
            let scrutinee = &match_children[1..with_at];
            if scrutinee.len() != 1 { continue; }
            let block = &match_children[with_at + 1..];
            if block.len() != 1 || tree.node(block[0]).kind != NodeKind::Block {
                continue;
            }
            let arms = real_children(block[0]);
            if arms.is_empty()
                || !arms.iter().all(|&c| tree.node(c).kind == NodeKind::Arm)
            {
                continue;
            }
            // The body matches on the parameter itself.
            if token_text(params[0]) != token_text(scrutinee[0]) {
                continue;
            }
            // One arm per line: the first arm starts below the `with` line.
            let with_tok = tree.node(match_children[with_at]);
            let Some(arm_span) = token_span(tree, arms[0]) else { continue };
            if line_of(source, arm_span.0) == line_of(source, with_tok.range.end) {
                continue;
            }
            let span_start = tree.node(first).range.start;
            let span = &source[span_start..with_tok.range.end];
            if span.contains("//") || span.contains("/*") {
                continue;
            }
            edits.push((span_start, with_tok.range.end, "function".to_string()));
            continue;
        }

        // D185: `(op)`.
        if params.len() == 2 && body.len() == 2 {
            // Each parameter is one identifier token.
            let single_ident = |p: u32| -> bool {
                let kids = real_children(p);
                kids.len() == 1 && tree.node(kids[0]).kind == NodeKind::Token
            };
            if !single_ident(params[0]) || !single_ident(params[1]) {
                continue;
            }
            // The body is `param1 <op> param2`.
            if tree.node(body[0]).kind != NodeKind::Path {
                continue;
            }
            if tree.node(body[1]).kind != NodeKind::BinOp {
                continue;
            }
            let rhs_children = real_children(body[1]);
            if rhs_children.len() != 2 {
                continue;
            }
            let op_tok = tree.node(rhs_children[0]);
            if op_tok.kind != NodeKind::Token {
                continue;
            }
            if token_text(body[0]) != token_text(params[0])
                || token_text(rhs_children[1]) != token_text(params[1])
            {
                continue;
            }
            let Some(end) = token_span(tree, body[1]).map(|s| s.1) else {
                continue;
            };
            let span_start = tree.node(first).range.start;
            let span = &source[span_start..end];
            if span.contains("//") || span.contains("/*") {
                continue;
            }
            edits.push((span_start, end, format!("({})", text(&op_tok.range))));
        }
    }
    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 5: the labelled `?` replaces `.map_err` / `.ok_or`
/// (D259: `.map_err(E::V)?` and `.ok_or(E::V)?` are non-canonical; D62's
/// combinator exception is amended accordingly, and D279 keeps `?`
/// propagating or wrapping on its own).
///
/// The shape is the method-call one the removal passes already use: a
/// `Member` named `map_err` or `ok_or` whose `Arg` is exactly `( path )`,
/// where the inner path is `ident (:: ident)+` (at least one `::`, so the
/// argument is a variant constructor, not a bare value). When that call
/// ends the operand of a `try` with no label of its own (D342), the
/// `.map_err(…)` is replaced by ` else .V`, with `V` the path's last
/// segment: `try result.map_err(ShipError::Label)` becomes `try result
/// else .Label`. Without a `try`, with an argument that is not an `E::V`
/// path, or where the next `else` belongs to an `if` or a `let`, the call
/// keeps its spelling.
///
/// The rewrite is a token-range edit, so it works on broken code too, and
/// is idempotent: the result holds no `map_err`/`ok_or` member.
fn labelled_try_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // Where each `try` ends.
    let mut tries: Vec<usize> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind == NodeKind::Try {
            tries.push(source[..node.range.end].trim_end().len());
        }
        if node.kind != NodeKind::Member {
            continue;
        }
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2
            || text(&tree.node(tokens[0]).range) != "."
            || (text(&tree.node(tokens[1]).range) != "map_err"
                && text(&tree.node(tokens[1]).range) != "ok_or")
        {
            continue;
        }
        let Some(&arg) = children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) else {
            continue;
        };
        // The argument is exactly `( path )`: `(`, one inner Arg, `)`.
        let arg_children: Vec<u32> = tree
            .child_ids(arg)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if arg_children.len() != 3 {
            continue;
        }
        let paren = |c: u32| {
            tree.node(c).kind == NodeKind::Token
                && (text(&tree.node(c).range) == "(" || text(&tree.node(c).range) == ")")
        };
        if !paren(arg_children[0])
            || !paren(arg_children[2])
            || tree.node(arg_children[1]).kind != NodeKind::Arg
        {
            continue;
        }
        // The inner argument is exactly one Path of `ident (:: ident)+`.
        let inner: Vec<u32> = tree
            .child_ids(arg_children[1])
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if inner.len() != 1 || tree.node(inner[0]).kind != NodeKind::Path {
            continue;
        }
        let path_tokens: Vec<u32> = tree
            .child_ids(inner[0])
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if path_tokens.is_empty() {
            continue;
        }
        let mut saw_colon_colon = false;
        let mut expect_ident = true;
        for &t in &path_tokens {
            let t_text = text(&tree.node(t).range);
            let ok = if expect_ident {
                t_text != "::"
            } else {
                t_text == "::"
            };
            if !ok {
                break;
            }
            if t_text == "::" {
                saw_colon_colon = true;
            }
            expect_ident = !expect_ident;
        }
        if !saw_colon_colon || expect_ident {
            continue; // not `ident (:: ident)+`, or unbalanced soup
        }
        let variant = text(&tree.node(*path_tokens.last().unwrap()).range).to_string();
        // A `try` must end with this call, and the next word must not be
        // the `else` of an `if` or a `let`.
        let end = tree.node(arg_children[2]).range.end;
        if !tries.contains(&end) || source[end..].trim_start().starts_with("else") {
            continue;
        }
        edits.push((tree.node(tokens[0]).range.start, end, format!(" else .{variant}")));
    }
    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 6: wrapping methods become wrapping operators (D180).
/// `hash.wrapping_mul(31)` becomes `hash *% 31`; `wrapping_add` becomes
/// `+%` and `wrapping_sub` becomes `-%`. The three operators are single
/// lexer tokens, so the rewrite is textual: the `.name(` and the `)` come
/// off and the operator goes between the object and the argument. A
/// method-call `Member` holds the `.` and the name token, and the call's
/// `()` sits in an `Arg` child of that `Member` (the same shape
/// `iter_mut_removal` above reads).
///
/// Both the paren-call form (`hash.wrapping_mul(31)`) and the juxtaposed
/// form (`hash.wrapping_mul 31`, an `Arg` without parens) are rewritten;
/// calls with no argument or a top-level comma (soup) are left alone. The
/// result re-parses as a `BinOp` on the single-token operator, so
/// `operator_spacing` below gives the operator its canonical spacing even
/// if the author's gaps were odd.
fn wrapping_op_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    // The first and last token of a node's subtree: the argument's text.
    fn token_bounds(tree: &crate::tree::Tree, id: u32) -> Option<(usize, usize)> {
        let mut first: Option<usize> = None;
        let mut last: Option<usize> = None;
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            for &c in tree.child_ids(id) {
                let child = tree.node(c);
                if child.kind == NodeKind::Token {
                    if first.map_or(true, |f| child.range.start < f) {
                        first = Some(child.range.start);
                    }
                    if last.map_or(true, |l| child.range.end > l) {
                        last = Some(child.range.end);
                    }
                }
                stack.push(c);
            }
        }
        match (first, last) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2 || text(&tree.node(tokens[0]).range) != "." {
            continue;
        }
        let op = match text(&tree.node(tokens[1]).range) {
            "wrapping_add" => "+%",
            "wrapping_sub" => "-%",
            "wrapping_mul" => "*%",
            _ => continue,
        };

        // The call's argument, in one of two shapes:
        // - paren form: an `Arg` inside the `Member`, whose children are
        //   `(`, the argument's own `Arg` node(s) and raw `,` tokens, `)`;
        // - juxtaposed form (D206): the `Arg` is a *sibling* of the
        //   `Member` under the enclosing `Path`.
        // One argument only: a paren call with two `Arg`s or a comma, or a
        // Path with two sibling `Arg`s, is soup and stays.
        let (arg_span, end) = match children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) {
            Some(&arg) => {
                let arg_children = tree.child_ids(arg).to_vec();
                let inner: Vec<u32> = arg_children
                    .iter()
                    .copied()
                    .filter(|&c| tree.node(c).kind == NodeKind::Arg)
                    .collect();
                let comma = arg_children.iter().any(|&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ","
                });
                let close = arg_children.iter().rev().find(|&&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ")"
                });
                if inner.len() != 1 || comma {
                    continue;
                }
                let Some(span) = token_bounds(tree, inner[0]) else { continue };
                let Some(close) = close else { continue }; // unbalanced soup
                (span, tree.node(*close).range.end)
            }
            None => {
                // Juxtaposed form (D206): the `Arg` is a sibling of the
                // `Path` (the enclosing node of the `Member`), not of it.
                let path = parent_of_node(tree, id);
                if path == u32::MAX || tree.node(path).kind != NodeKind::Path {
                    continue;
                }
                let parent = parent_of_node(tree, path);
                if parent == u32::MAX {
                    continue;
                }
                let siblings = tree.child_ids(parent).to_vec();
                let args: Vec<u32> = siblings
                    .iter()
                    .copied()
                    .filter(|&c| tree.node(c).kind == NodeKind::Arg)
                    .collect();
                if args.len() != 1 {
                    continue;
                }
                let Some(span) = token_bounds(tree, args[0]) else { continue };
                (span, tree.node(args[0]).range.end)
            }
        };
        let arg_text = &source[arg_span.0..arg_span.1];
        edits.push((tree.node(tokens[0]).range.start, end, format!(" {op} {arg_text}")));
    }
    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 8: `*score = 0` on a binding becomes `score = 0`
/// (D276).
///
/// A name bound through `&mut` stands for the place itself, so the `*` of an
/// assignment to a bound name is removed: `*score = 0` and `*score += 1`
/// become `score = 0` and `score += 1`, spaced spellings (`* score = 0`)
/// included. The target must be a single identifier — `*self.score = 0` (a
/// field: an explicit dereference of a reference value, D276) and a
/// parenthesised target keep their `*`, and a `*` that prefixes an
/// expression (`let y = *x`) is never touched: `*` remains for reads.
///
/// The machine rewrite says "on a binding", but the formatter cannot see
/// types, and a raw-pointer write cannot be told apart from a `&mut`-bound
/// place syntactically, so every single-identifier `*x = …` target is
/// rewritten. No doc or fixture writes through a raw pointer yet.
/// // DESIGN-Q: should a raw-pointer write (`*ptr = 0`) keep its `*`?
fn deref_assign_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();

    // Walk with parents; an `AssignStmt`'s left-hand side is the sibling
    // Prefix in front of it (`statement` parses the expression first, then
    // opens the AssignStmt around the operator and the right-hand side).
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push((c, id));
        }
        // The AssignStmt's left-hand side is a sibling in its parent's
        // children, so the walk needs the parent, not the node's children.
        if tree.node(id).kind != NodeKind::AssignStmt || parent == u32::MAX {
            continue;
        }
        // The non-trivia sibling just before the AssignStmt.
        let siblings = tree.child_ids(parent).to_vec();
        let Some(index) = siblings.iter().position(|&c| c == id) else {
            continue;
        };
        let Some(lhs) = siblings[..index]
            .iter()
            .copied()
            .rev()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };
        if tree.node(lhs).kind != NodeKind::Prefix {
            continue;
        }
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        let lhs_children = tree.child_ids(lhs).to_vec();
        // The operator token must be `*` (the only token a Prefix holds).
        let Some(star) = lhs_children
            .iter()
            .copied()
            .find(|&c| {
                let child = tree.node(c);
                child.kind == NodeKind::Token && text(&child.range) == "*"
            })
        else {
            continue;
        };
        let Some(operand) = lhs_children
            .iter()
            .copied()
            .find(|&c| tree.node(c).kind == NodeKind::Path)
        else {
            continue;
        };
        // The operand is a single identifier: its Path has exactly one
        // non-trivia child, a Token (`*self.score` holds a Member and
        // keeps its `*`).
        let real: Vec<u32> = tree
            .child_ids(operand)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if real.len() != 1 || tree.node(real[0]).kind != NodeKind::Token {
            continue;
        }
        let operand_start = tree.node(real[0]).range.start;
        let star_start = tree.node(star).range.start;
        // Drop the `*` and any space between it and the name; the newline
        // or indentation ahead of the Prefix stays.
        edits.push((star_start, operand_start, ""));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: a literal's type suffix moves to the binding (D44): types go on
/// the binding (`let n: u32 = 0`) or come from context, and suffixes like
/// `0_u32` don't exist canonically (the second `check --canonical` example
/// in `toolchain.md`). The lexer keeps the suffix inside the Literal token
/// (`0_u32` is one token), so this pass reads it from the token text: a
/// `_` followed by an ASCII letter is the suffix (`1_000` and `0b0000_1111`
/// are digit separators, `_`-then-digit). The suffix is deleted everywhere;
/// when the literal is the direct value of a `let` binding with no type
/// annotation, `: type` is inserted after the pattern (`let mut count =
/// 0_u32` → `let mut count: u32 = 0`). When the binding already has an
/// annotation, or the literal is not a binding's direct value, the suffix
/// is only deleted (the type comes from context or the annotation).
fn literal_suffix_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    // (node, parent, grandparent).
    let mut stack: Vec<(u32, u32, u32)> = vec![(tree.root, u32::MAX, u32::MAX)];
    while let Some((id, parent, grandparent)) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push((c, id, parent));
        }
        let node = tree.node(id);
        if node.kind != NodeKind::Token {
            continue;
        }
        let bytes = tree.source.as_bytes();
        let range = node.range.clone();
        // A literal starts with a digit (`0_u32`, `0x_ff`, `1.5`).
        if !bytes.get(range.start).is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        let text = &tree.source[range.clone()];
        // Its `_`-then-letter suffix, if any. `1_000` and `0b0000_1111`
        // are digit separators (`_`-then-digit) and never match.
        let suffix = (0..text.len()).find(|&i| {
            text.as_bytes()[i] == b'_'
                && text.as_bytes().get(i + 1).is_some_and(|n| n.is_ascii_alphabetic())
        });
        let Some(suffix) = suffix else {
            continue;
        };
        let type_name = &text[suffix + 1..];

        // Move the type onto the binding when this literal is the value of
        // a `let` that has no annotation yet. The parser wraps every atom
        // in a `Path` node (pre-existing shape), so the literal's parent
        // is that Path and the grandparent is the LetStmt.
        if parent != u32::MAX
            && grandparent != u32::MAX
            && tree.node(parent).kind == NodeKind::Path
            && tree.node(grandparent).kind == NodeKind::LetStmt
        {
            let siblings = tree.child_ids(grandparent).to_vec();
            let has_annotation = siblings
                .iter()
                .any(|&c| tree.node(c).kind == NodeKind::TypeAnnot);
            // The Path must be the binding's value: every other child of the
            // LetStmt is trivia, the pattern, a keyword (`let`/`mut`) or the
            // `=` token — nothing else.
            let is_value = siblings.contains(&parent)
                && siblings.iter().copied().all(|c| {
                    let n = tree.node(c);
                    match n.kind {
                        NodeKind::Trivia(_) | NodeKind::Pattern => true,
                        NodeKind::Path => c == parent,
                        NodeKind::Token => {
                            let t = &tree.source[n.range.clone()];
                            c == parent || t == "let" || t == "mut" || t == "="
                        }
                        _ => false,
                    }
                });
            if !has_annotation && is_value {
                if let Some(pattern) = siblings.iter().copied().find(|&c| {
                    tree.node(c).kind == NodeKind::Pattern
                }) {
                    edits.push((
                        tree.node(pattern).range.end,
                        tree.node(pattern).range.end,
                        format!(": {type_name}"),
                    ));
                }
            }
        }
        // Delete `_suffix`; the digits stay.
        edits.push((range.start + suffix, range.end, String::new()));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 20 owns **`.into()` → `Target::from x`** (D45:
/// "`Target::from(x)` and `Target::try_from(x)` only. No `.into()`, no
/// `as` casts"). A conversion always names its target (syntax-sketch:
/// "Conversions always name the target type"), and the formatter can see
/// the target only where it is written: the type annotation of the binding
/// or definition the `.into()` is the value of (D44: the type goes on the
/// binding). The rewrite replaces the `.into()` member call with
/// `Target::from `, written touching the operand: `let x: String =
/// y.into()` → `let x: String = String::from y`.
///
/// Shapes handled (all verified with `dump_trees`):
/// - the value `Path` is a direct child of its owner — a statement binding
///   (`LetStmt`), a definition or impl binding (`Def`, through its
///   `DefBody`) and a `const` item (`ConstItem`, whose annotation is a
///   `Type` node). A multi-line value — a deeper line after `=` opens a
///   Block (D204) — keeps its spelling, like `literal_suffix_removal`.
/// - the touching form (`y.into()`: the empty `()` is an `Arg` inside the
///   `Member`) and the juxtaposed spaced form (`y.into ()`: the `()` is an
///   `Arg` sibling of the `Path`, D206 — `call_spacing` leaves it alone,
///   because its `Arg` branch wants a `Path` parent).
/// - an operand chain (`self.raw.into()` → `String::from self.raw`): the
///   insert goes before the operand's first non-trivia child (session 17's
///   lesson) and the `.into()` `Member` — the last non-trivia child of the
///   `Path` — goes with its leading gap.
///
/// Guards:
/// - the owner's annotation must be exactly one token whose text starts
///   with an ASCII letter (`String`, `u32`): a generics annotation
///   (`Vector<u32>` — a `Generics` node), an optional annotation
///   (`String?` — two tokens) and no annotation at all keep their spelling
///   (DESIGN-Q below).
/// - the operand→dot gap and the `into`→`()` gap must be whitespace on one
///   line, and the `()` must hold only whitespace trivia: a comment keeps
///   the author's spelling (the rewrite would eat it).
/// - `.try_from()` is not in the machine list: the docs spell no
///   non-canonical form for it, so nothing rewrites it here.
///
/// DESIGN-Q: does a `.into()` whose target is not the binding's annotation
/// keep its spelling? The formatter cannot see inference (`let x =
/// y.into()`) or a parameter type from the `.nzi` (`push (z.into ())`), so
/// every other `.into()` keeps its spelling; the D256 syntactic-guard
/// precedent is the basis.
fn into_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    // An empty `()` argument: every token under the `Arg` is exactly `(`
    // then `)`, and every non-token leaf is whitespace trivia — a comment
    // keeps the author's spelling. The juxtaposed form wraps the `()` in a
    // `Path`/`Parens` (every atom is a Path), so the check walks the `Arg`.
    let empty_arg = |arg: u32| -> bool {
        let mut tokens: Vec<u32> = Vec::new();
        let mut stack = vec![arg];
        let mut ok = true;
        while let Some(id) = stack.pop() {
            for &c in tree.child_ids(id) {
                let node = tree.node(c);
                match node.kind {
                    NodeKind::Token => tokens.push(c),
                    NodeKind::Trivia(TriviaKind::Whitespace) => {}
                    NodeKind::Path | NodeKind::Parens => stack.push(c),
                    _ => ok = false,
                }
            }
        }
        ok && tokens.len() == 2
            && text(&tree.node(tokens[0]).range) == "("
            && text(&tree.node(tokens[1]).range) == ")"
    };

    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        // A member whose tokens are exactly `.` and `into`.
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() != 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != "into"
        {
            continue;
        }

        // The gap before the dot — the `Member`'s leading trivia — must be
        // whitespace on one line; a comment or a line break keeps the
        // author's spelling (the rewrite would eat it).
        let dot = tokens[0];
        if children
            .iter()
            .copied()
            .take_while(|&c| c != dot)
            .any(|c| {
                let node = tree.node(c);
                !(matches!(node.kind, NodeKind::Trivia(TriviaKind::Whitespace))
                    && source[node.range.clone()].chars().all(|c| c == ' ' || c == '\t'))
            })
        {
            continue;
        }

        // The `Member` is the last non-trivia child of a `Path`, with an
        // operand before it.
        let path = parent_of_node(tree, id);
        if path == u32::MAX || tree.node(path).kind != NodeKind::Path {
            continue;
        }
        let path_children = tree.child_ids(path).to_vec();
        let last = path_children
            .iter()
            .copied()
            .rev()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
        let Some(operand) = path_children
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue; // no operand (soup)
        };
        if last != Some(id) || operand == id {
            continue;
        }

        // The operand's effective start: its first non-trivia child's start
        // — whitespace between tokens is a Trivia child inside the
        // operand's node (session 17's lesson).
        let operand_start = tree
            .child_ids(operand)
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .map(|c| tree.node(c).range.start)
            .unwrap_or(tree.node(operand).range.start);

        // The owner of the value position: a statement binding (`LetStmt`),
        // a definition's body (`DefBody`, under a `Def`) or a `const` item's
        // value (`ConstItem`). A multi-line value (a Block, D204) keeps its
        // spelling, like `literal_suffix_removal`.
        let path_parent = parent_of_node(tree, path);
        let owner = if path_parent != u32::MAX && tree.node(path_parent).kind == NodeKind::DefBody {
            parent_of_node(tree, path_parent)
        } else {
            path_parent
        };
        if owner == u32::MAX
            || !matches!(
                tree.node(owner).kind,
                NodeKind::LetStmt | NodeKind::Def | NodeKind::ConstItem
            )
        {
            continue;
        }

        // The annotation names the target: exactly one token whose text
        // starts with an ASCII letter.
        let annot = tree
            .child_ids(owner)
            .iter()
            .copied()
            .find(|&c| matches!(tree.node(c).kind, NodeKind::TypeAnnot | NodeKind::Type));
        let Some(annot) = annot else { continue };
        let real: Vec<u32> = tree
            .child_ids(annot)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if real.len() != 1 || tree.node(real[0]).kind != NodeKind::Token {
            continue;
        }
        let target = text(&tree.node(real[0]).range);
        if !target
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        {
            continue;
        }

        // The deletion end: the touching form's `()` is inside the `Member`;
        // the juxtaposed spaced form's empty `()` (D206) is the `Path`'s
        // next non-trivia sibling.
        let deletion_end = match children
            .iter()
            .copied()
            .find(|&c| tree.node(c).kind == NodeKind::Arg)
        {
            Some(arg) => {
                if !empty_arg(arg) {
                    continue; // `y.into(x)`: `into` takes no argument
                }
                let close = tree
                    .child_ids(arg)
                    .iter()
                    .copied()
                    .rev()
                    .find(|&c| {
                        let node = tree.node(c);
                        node.kind == NodeKind::Token && text(&node.range) == ")"
                    });
                let Some(close) = close else { continue }; // unbalanced soup
                tree.node(close).range.end
            }
            None => {
                let owner_children = tree.child_ids(path_parent).to_vec();
                let Some(pos) = owner_children.iter().position(|&c| c == path) else {
                    continue;
                };
                let next = owner_children[pos + 1..]
                    .iter()
                    .copied()
                    .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
                let Some(next) = next else { continue };
                if tree.node(next).kind != NodeKind::Arg || !empty_arg(next) {
                    continue;
                }
                // The gap between the `Member` and the `()` must be
                // whitespace on one line.
                if !source[tree.node(id).range.end..tree.node(next).range.start]
                    .chars()
                    .all(|c| c == ' ' || c == '\t')
                {
                    continue;
                }
                tree.node(next).range.end
            }
        };

        // `Target::from ` touching the operand; the `.into()` goes with its
        // leading gap and its `()`.
        edits.push((operand_start, operand_start, format!("{target}::from ")));
        edits.push((tree.node(id).range.start, deletion_end, String::new()));
    }

    apply_edits(source, edits)
}

/// Task 15, session 15 owns **`Option<T>` → `T?`** (D140: "`T?` is the one
/// spelling of `Option<T>`"). The rewrite finds every `Option` ident that
/// opens a generics list in a type position and replaces `Option<inner>`
/// with `inner?`. Two tree shapes carry the list: a `Generics` node after
/// the `Option` token (annotations, `val` lines, fields, parameters, alias
/// right-hand sides), or flat `<`…`>` tokens inside a `Params` group or an
/// outer `Generics` list (`Vector<Option<u32>>`).
///
/// Guards:
/// - the parent must be a type position. A declaration name (`struct
///   Option<T>`, `type Option<T> = …`, `let Option<T> x`) and an expression
///   path (`let y = Option<User>`, `use Option<User>`) keep their spelling —
///   D140's rewrite is "Option<User> in a type".
/// - `::` before `Option` makes it a path segment (`std::Option<User>`):
///   the segment keeps its path (DESIGN-Q below).
/// - the list must hold one argument: a top-level comma (`Option<A, B>`) is
///   not the `Option<T>` shape.
/// - a line or doc comment inside the span keeps the author's spelling (the
///   rewrite would eat it); block comments are tokens until task 19 makes
///   them trivia, and survive inside the replacement.
///
/// D140: "`?` applies to the whole type before it, so `&User?` is an
/// optional reference, and a reference to an option is written `&(User?)`".
/// `&Option<User>` is a reference to an option, so under `&`/`*mut`/`*const`
/// the replacement is parenthesised: `&(User?)`.
///
/// Nested `Option<Option<u32>>` reaches its fixed point `u32??`: one round
/// rewrites the outermost `Option` (the inner one's edit overlaps the outer
/// one's span and is skipped by `apply_edits`), and the pass reruns on the
/// result until no edit applies. Every round that edits shortens the source
/// by at least five bytes, so the loop stops.
///
/// DESIGN-Q: `std::Option<User>` keeps its path — the rewrite replaces the
/// `Option` ident with a suffix on its argument, which does not compose with
/// a path segment (`std::User?` would read as the optional `std::User`, a
/// different type). The docs spell only the bare `Option<User>`.
fn optional_type_removal(source: &str) -> String {
    let mut current = source.to_string();
    for _ in 0..1000 {
        let once = optional_type_round(&current);
        if once == current {
            break;
        }
        current = once;
    }
    current
}

fn optional_type_round(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |c: u32| tree.source[tree.node(c).range.clone()].to_string();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push((c, id));
        }
        let node = tree.node(id);
        if node.kind != NodeKind::Token || tree.source[node.range.clone()] != *"Option" {
            continue;
        }
        if parent == u32::MAX {
            continue;
        }
        let parent_kind = tree.node(parent).kind;
        // Type positions only (D140: "Option<User> in a type"). A
        // declaration name (StructItem/EnumItem/TraitItem/ImplItem/
        // TypeAlias/DefName) and an expression path (Path — `let y =
        // Option<User>`, `use Option<User>`) keep their spelling.
        if !matches!(
            parent_kind,
            NodeKind::Type
                | NodeKind::TypeRef
                | NodeKind::TypePtr
                | NodeKind::TypeArray
                | NodeKind::TypeTuple
                | NodeKind::TypeArrow
                | NodeKind::TypeAnnot
                | NodeKind::ValLine
                | NodeKind::Field
                | NodeKind::LabeledParam
                | NodeKind::Params
                | NodeKind::Generics
        ) {
            continue;
        }
        // D140: a reference to an option is `&(User?)`, so under `&`/`*mut`/
        // `*const` the replacement is parenthesised and `?` binds to the
        // argument, not to the reference.
        let parenthesised = matches!(parent_kind, NodeKind::TypeRef | NodeKind::TypePtr);

        let siblings = tree.child_ids(parent).to_vec();
        let Some(idx) = siblings.iter().position(|&c| c == id) else {
            continue;
        };
        // `std::Option<User>`: `Option` preceded by `::` is a path segment
        // and keeps its path.
        let prev = siblings[..idx]
            .iter()
            .rev()
            .find(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
        if prev.is_some_and(|&c| tree.node(c).kind == NodeKind::Token && text(c) == "::") {
            continue;
        }
        // The next non-trivia sibling opens the generics list: a `Generics`
        // node, or a flat `<` token inside a `Params` group or an outer
        // `Generics` list.
        let Some(&next) = siblings[idx + 1..]
            .iter()
            .find(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };

        // `lt`/`gt`: the opening `<` and the `>` that closes it; `inner`:
        // the children between them; `zone`: every child between the
        // `Option` token and `gt` (the comment check).
        let (lt, gt, inner, zone): (u32, u32, Vec<u32>, Vec<u32>);
        match tree.node(next).kind {
            NodeKind::Generics => {
                let gchildren = tree.child_ids(next).to_vec();
                let lp = gchildren
                    .iter()
                    .position(|&c| tree.node(c).kind == NodeKind::Token && text(c) == "<");
                let gp = gchildren
                    .iter()
                    .rposition(|&c| tree.node(c).kind == NodeKind::Token && text(c) == ">");
                let (Some(lp), Some(gp)) = (lp, gp) else {
                    continue;
                };
                if lp >= gp {
                    continue;
                }
                lt = gchildren[lp];
                gt = gchildren[gp];
                inner = gchildren[lp + 1..gp].to_vec();
                zone = siblings[idx + 1..]
                    .iter()
                    .take_while(|&&c| c != next)
                    .copied()
                    .chain(inner.iter().copied())
                    .collect();
            }
            NodeKind::Token if text(next) == "<" => {
                // A flat `<`…`>` list: scan the siblings after `<` for the
                // `>` that closes it (the lexer splits `>>` into two
                // tokens, so the scan counts nesting depth).
                lt = next;
                let lp = siblings
                    .iter()
                    .position(|&c| c == lt)
                    .expect("the opening `<` is a sibling");
                let mut depth = 1u32;
                let mut gp = None;
                for (k, &c) in siblings[lp + 1..].iter().enumerate() {
                    if tree.node(c).kind == NodeKind::Token {
                        match text(c).as_str() {
                            "<" => depth += 1,
                            ">" => {
                                depth -= 1;
                                if depth == 0 {
                                    gp = Some(lp + 1 + k);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let Some(gp) = gp else {
                    continue;
                };
                gt = siblings[gp];
                inner = siblings[lp + 1..gp].to_vec();
                zone = siblings[idx + 1..lp]
                    .iter()
                    .copied()
                    .chain(inner.iter().copied())
                    .collect();
            }
            _ => continue,
        }

        // A line or doc comment inside the span keeps the author's spelling:
        // the rewrite would eat it. Block comments are tokens until task 19
        // makes them trivia, and survive inside the replacement.
        let has_comment = zone.iter().any(|&c| {
            matches!(
                tree.node(c).kind,
                NodeKind::Trivia(crate::lexer::TriviaKind::LineComment)
                    | NodeKind::Trivia(crate::lexer::TriviaKind::DocComment)
            )
        });
        if has_comment {
            continue;
        }

        // One argument only: a top-level comma (`Option<A, B>`) is not the
        // `Option<T>` shape.
        let mut depth = 0i32;
        let mut top_comma = false;
        for &c in &inner {
            if tree.node(c).kind != NodeKind::Token {
                continue;
            }
            match text(c).as_str() {
                "<" | "(" | "[" | "{" => depth += 1,
                ">" | ")" | "]" | "}" => depth -= 1,
                "," if depth == 0 => top_comma = true,
                _ => {}
            }
        }
        if top_comma {
            continue;
        }

        let inner_text = tree.source[tree.node(lt).range.end..tree.node(gt).range.start]
            .trim()
            .to_string();
        if inner_text.is_empty() {
            continue;
        }
        let replacement = if parenthesised {
            format!("({inner_text}?)")
        } else {
            format!("{inner_text}?")
        };
        edits.push((tree.node(id).range.start, tree.node(gt).range.end, replacement));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Split token indices into top-level comma-separated groups; the commas
/// themselves are dropped. An empty group (a trailing comma) stays empty.
fn comma_groups(tokens: &[Token], indices: &[usize]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![Vec::new()];
    let mut depth = 0u32;
    for &i in indices {
        match tokens[i].kind {
            TokenKind::Punct(Punct::Lt | Punct::LBracket | Punct::LParen | Punct::LBrace) => depth += 1,
            TokenKind::Punct(Punct::Gt | Punct::RBracket | Punct::RParen | Punct::RBrace) => depth = depth.saturating_sub(1),
            TokenKind::Punct(Punct::Comma) if depth == 0 => {
                groups.push(Vec::new());
                continue;
            }
            _ => {}
        }
        groups.last_mut().unwrap().push(i);
    }
    groups
}

/// The source text of a comma group, verbatim.
fn group_text(source: &str, tokens: &[Token], group: &[usize]) -> String {
    if group.is_empty() {
        return String::new();
    }
    source[tokens[group[0]].range.start..tokens[*group.last().unwrap()].range.end].to_string()
}

/// A group's leading name: its first token when it is an identifier or a
/// lifetime, so a bound can be matched against a generics entry.
fn group_key(source: &str, tokens: &[Token], group: &[usize]) -> Option<String> {
    match tokens.get(*group.first()?)?.kind {
        TokenKind::Ident | TokenKind::Lifetime => Some(tokens[group[0]].text(source).to_string()),
        _ => None,
    }
}

/// Task 15, session 18: `Status::Pending` becomes `.Pending` wherever
/// that resolves (D257). `.V` resolves to the one enum in scope that has
/// a variant of that name; when two enums do, the error names both and the
/// path picks one, so the path form is canonical there. The formatter
/// cannot see the whole scope, so the guard is file-local: the enums
/// declared in this file (an `enum` item's name is the token after the
/// `enum` keyword; each `|` line's first token after `|` is a variant
/// name, D182) go into a variant-name → enum-names map, and a path whose
/// non-trivia children are exactly the three tokens `E`, `::`, `V` — both
/// names starting with a capital letter (PascalCase, D16/D182) — is
/// rewritten to `.V` exactly when the map has one enum named `E` declaring
/// `V`. The gap between the tokens must be whitespace on one line (the
/// rewrite replaces `E::` with `.` and would eat a comment or a line
/// break); anything else — an undeclared variant (`Job::Queued`,
/// `T::IS_COPY`, `sqlite::SQLITE_OK`), a qualified path, a member chain,
/// a generics list, `Self::Pending`, a `use`-imported enum — keeps its
/// spelling. Idempotent: `.V` is a `Variant`, not a three-token `Path`.
fn variant_path_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    // The file-local scope: a variant name and the enums declared in this
    // file that carry it.
    let mut owners: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::EnumItem {
            continue;
        }
        // The enum's name is the first token after the `enum` keyword.
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        let Some(&name_id) = tokens.get(1) else {
            continue;
        };
        let name = text(&tree.node(name_id).range).to_string();
        // Every `|` line under the enum names a variant (D182); the
        // variant's name is the token after the `|`.
        let mut vstack: Vec<u32> = vec![id];
        while let Some(vid) = vstack.pop() {
            let vchildren = tree.child_ids(vid).to_vec();
            vstack.extend(vchildren.iter().copied());
            if tree.node(vid).kind != NodeKind::EnumVariant {
                continue;
            }
            let vtokens: Vec<u32> = vchildren
                .iter()
                .copied()
                .filter(|&c| tree.node(c).kind == NodeKind::Token)
                .collect();
            if let Some(&vname_id) = vtokens.get(1) {
                let vname = text(&tree.node(vname_id).range).to_string();
                owners.entry(vname).or_default().push(name.clone());
            }
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Path {
            continue;
        }
        // Exactly three token children — `E`, `::`, `V` — and no other
        // non-trivia child: a generics list or a member chain keeps the
        // author's spelling.
        let sig: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if sig.len() != 3
            || !sig.iter().all(|&c| tree.node(c).kind == NodeKind::Token)
        {
            continue;
        }
        let e = text(&tree.node(sig[0]).range);
        if text(&tree.node(sig[1]).range) != "::" {
            continue;
        }
        let v = text(&tree.node(sig[2]).range);
        if !e.chars().next().is_some_and(|c| c.is_uppercase())
            || !v.chars().next().is_some_and(|c| c.is_uppercase())
        {
            continue;
        }
        // The gap between the tokens is whitespace on one line: the
        // rewrite replaces `E::` with `.` and would eat a comment or a
        // line break.
        let gap = &source[tree.node(sig[0]).range.end..tree.node(sig[2]).range.start];
        if !gap.replace("::", "").chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        // `.V` resolves: exactly one enum in the file declares the
        // variant, and the path names it.
        let Some(enums) = owners.get(v) else {
            continue;
        };
        if enums.len() != 1 || enums[0] != e {
            continue;
        }
        edits.push((
            tree.node(sig[0]).range.start,
            tree.node(sig[2]).range.start,
            ".",
        ));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 21 owns **`.clone()` on an `Rc` → `.share()`** (D82:
/// "`Rc` and `Arc` don't implement `Clone`, so `.clone()` always means a
/// real copy" — on an `Rc`/`Arc` the increment is the reference-count
/// `.share()`, and the machine list says `.clone()` on an `Rc` becomes
/// `.share()`). The formatter cannot see types, so the guard is file-local
/// on the D256/D278 precedent.
///
/// Pass 1 collects the names bound to an `Rc`/`Arc` in this file:
/// - a binding whose annotation opens an `Rc` or `Arc` generics list
///   (`let texture: Arc<Texture> = …` — the annotation's real children are
///   the `Rc`/`Arc` token and a `Generics` node);
/// - a binding whose value is an `Rc::new` / `Arc::new` path (the three
///   tokens in a row, the `Box::new` guard's shape — `let clicks = Rc::new
///   (…)`).
///
/// Pass 2 renames the `clone` token to `share` on a `Member` whose tokens
/// are exactly `.` `clone`, whose empty `()` has one of the two shapes
/// (`into_removal`'s: the touching form's `Arg` inside the `Member`, or
/// the juxtaposed spaced form's empty `Arg` sibling of the `Path`, D206),
/// and whose `Path`'s first non-trivia child is a single Token whose text
/// is one of the collected names, with the `Member` as the next
/// non-trivia child — the receiver is exactly one such name. The rewrite is
/// a token-range edit on the method name only, so gaps, comments and the
/// spacing passes are untouched, and the pass is idempotent (no `clone`
/// member is left).
///
/// Kept, with the reason: a `.clone()` on any other name — a deep copy is
/// still `.clone()` (D81: `pixels.clone()`), and a file without an
/// `Rc`/`Arc` binding rewrites nothing; a receiver chain or field
/// (`self.texture.clone()`, `make ().clone()`) — the formatter cannot see
/// the field's type; a `.clone()` with an argument, a comment inside the
/// `()`, or a non-whitespace gap between the member and its `()`; and a
/// parameter type from the `.nzi` (`push (z.clone ())`) — D44's dependency.
///
/// DESIGN-Q: does a `.clone()` on a field or chain whose element type is an
/// `Rc`/`Arc` keep its spelling? The formatter cannot see the type of
/// `self.texture`, so only single-name receivers bound to an `Rc`/`Arc` in
/// this file are rewritten (the D256 syntactic-guard precedent).
fn rc_clone_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    // Pass 1: the names bound to an `Rc` or `Arc` in this file.
    let mut rc_names: Vec<String> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::LetStmt {
            continue;
        }
        // The binding's name: the first token inside its Pattern.
        let name = children
            .iter()
            .copied()
            .find(|&c| tree.node(c).kind == NodeKind::Pattern)
            .and_then(|pattern| {
                tree.child_ids(pattern)
                    .iter()
                    .copied()
                    .find(|&c| tree.node(c).kind == NodeKind::Token)
                    .map(|c| text(&tree.node(c).range).to_string())
            });
        let Some(name) = name else { continue };

        // The annotation: a token `Rc` or `Arc` followed by a generics
        // list.
        let annotated = children
            .iter()
            .copied()
            .find(|&c| matches!(tree.node(c).kind, NodeKind::TypeAnnot | NodeKind::Type))
            .map(|annot| {
                let real: Vec<u32> = tree
                    .child_ids(annot)
                    .iter()
                    .copied()
                    .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
                    .collect();
                real.len() >= 2
                    && tree.node(real[0]).kind == NodeKind::Token
                    && (text(&tree.node(real[0]).range) == "Rc"
                        || text(&tree.node(real[0]).range) == "Arc")
                    && tree.node(real[1]).kind == NodeKind::Generics
            })
            .unwrap_or(false);

        // The value: an `Rc::new` / `Arc::new` path (the three tokens in a
        // row, a direct child of the binding).
        let built = children.iter().copied().any(|c| {
            if tree.node(c).kind != NodeKind::Path {
                return false;
            }
            let tokens: Vec<String> = tree
                .child_ids(c)
                .iter()
                .copied()
                .filter(|&t| tree.node(t).kind == NodeKind::Token)
                .map(|t| text(&tree.node(t).range).to_string())
                .collect();
            tokens.len() >= 3
                && (tokens[0] == "Rc" || tokens[0] == "Arc")
                && tokens[1] == "::"
                && tokens[2] == "new"
        });

        if annotated || built {
            rc_names.push(name);
        }
    }
    if rc_names.is_empty() {
        return source.to_string();
    }

    // An empty `()` argument (the `into_removal` shape): every token under
    // the `Arg` is `(` then `)`, and every non-token leaf is whitespace
    // trivia — a comment keeps the author's spelling.
    let empty_arg = |arg: u32| -> bool {
        let mut tokens: Vec<u32> = Vec::new();
        let mut stack = vec![arg];
        let mut ok = true;
        while let Some(id) = stack.pop() {
            for &c in tree.child_ids(id) {
                let node = tree.node(c);
                match node.kind {
                    NodeKind::Token => tokens.push(c),
                    NodeKind::Trivia(TriviaKind::Whitespace) => {}
                    NodeKind::Path | NodeKind::Parens => stack.push(c),
                    _ => ok = false,
                }
            }
        }
        ok && tokens.len() == 2
            && text(&tree.node(tokens[0]).range) == "("
            && text(&tree.node(tokens[1]).range) == ")"
    };

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Member {
            continue;
        }
        // A member whose tokens are exactly `.` and `clone`.
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() != 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != "clone"
        {
            continue;
        }

        // The receiver: the `Member` is the second non-trivia child of a
        // `Path` whose first non-trivia child is one Token whose text is a
        // name bound to an `Rc`/`Arc` in this file. A chain or a field
        // (`self.texture.clone()`, `make ().clone()`) keeps its spelling.
        let path = parent_of_node(tree, id);
        if path == u32::MAX || tree.node(path).kind != NodeKind::Path {
            continue;
        }
        let real: Vec<u32> = tree
            .child_ids(path)
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if real.len() < 2 || real[1] != id {
            continue;
        }
        if tree.node(real[0]).kind != NodeKind::Token
            || !rc_names.iter().any(|n| n == text(&tree.node(real[0]).range))
        {
            continue;
        }

        // The empty `()`: inside the `Member` (the touching form) or the
        // `Path`'s next non-trivia sibling (the juxtaposed spaced form,
        // D206 — `into_removal`'s two shapes).
        let has_empty = match children
            .iter()
            .copied()
            .find(|&c| tree.node(c).kind == NodeKind::Arg)
        {
            Some(arg) => empty_arg(arg),
            None => {
                let path_parent = parent_of_node(tree, path);
                if path_parent == u32::MAX {
                    false
                } else {
                    let siblings = tree.child_ids(path_parent).to_vec();
                    let pos = siblings.iter().position(|&c| c == path);
                    let next = pos.and_then(|pos| {
                        siblings[pos + 1..]
                            .iter()
                            .copied()
                            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
                    });
                    match next {
                        Some(next)
                            if tree.node(next).kind == NodeKind::Arg && empty_arg(next) =>
                        {
                            // The gap between the member and the `()` must
                            // be whitespace on one line.
                            source[tree.node(id).range.end..tree.node(next).range.start]
                                .chars()
                                .all(|c| c == ' ' || c == '\t')
                        }
                        _ => false,
                    }
                }
            }
        };
        if !has_empty {
            continue;
        }

        // Rename the method: `clone` → `share`. The gap, the `()` and
        // everything else stay as the author wrote them.
        edits.push((
            tree.node(tokens[1]).range.start,
            tree.node(tokens[1]).range.end,
            "share",
        ));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 16: `where` clause → angle brackets (D41/D215).
///
/// D41 spells trait bounds inline only — `<T: Bound>` after the name
/// (D215) — so a `where` clause is the non-canonical spelling, and the
/// formatter moves it into the angle brackets: `let f x where T: Shape =`
/// becomes `let f<T: Shape> x =`. The clause is the run of tokens after the
/// `where` ident up to the `=` that opens the body (D204), or to the end of
/// the `where` line (a `val` line or an item header ends there); the
/// whitespace-only gap after the content is consumed, so the rewrite leaves
/// no double space (`let f x =`). A `.where` member access, a `where::foo`
/// path segment and a `where` in the declaration's name position (right
/// after a declaration keyword, e.g. `let where x =`) are names and stay.
///
/// When the name already has a generics list, the bounds merge into it: a
/// bound whose leading name matches an existing entry replaces that entry
/// (`f<T> where T: Shape` → `f<T: Shape>`); a bound that matches nothing is
/// appended (`f<T> where U: Ord` → `f<T, U: Ord>`). A comment inside the
/// clause or inside the generics list keeps the author's spelling (the
/// rewrite would eat or rebuild it), and so does a bare `where` with no
/// bound. The rewrite is a token-range edit, so it works on broken code
/// too, and it is idempotent: after the move no `where` ident is left in
/// the signature.
fn where_clause_removal(source: &str) -> String {
    let lexed = lex(source);
    let tokens = &lexed.tokens;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::Ident || token.text(source) != "where" || token.multiline {
            continue;
        }
        // `.where` and `::where` are a member access and a path segment;
        // `where::foo` is a path segment; a `where` right after a
        // declaration keyword is the declaration's own name.
        if index > 0
            && matches!(
                tokens[index - 1].kind,
                TokenKind::Punct(Punct::Dot)
                    | TokenKind::Punct(Punct::ColonColon)
                    | TokenKind::Keyword(_)
            )
        {
            continue;
        }
        if tokens
            .get(index + 1)
            .is_some_and(|t| t.kind == TokenKind::Punct(Punct::ColonColon))
        {
            continue;
        }

        // The clause content: the tokens after `where`, up to the `=` that
        // opens the body (D204) or to the end of the `where` line. A bare
        // `where` with no bound stays.
        let mut depth = 0u32;
        let mut content: Vec<usize> = Vec::new();
        for (offset, t) in tokens.iter().enumerate().skip(index + 1) {
            if t.line != token.line {
                break;
            }
            match t.kind {
                TokenKind::Punct(Punct::Lt | Punct::LBracket | Punct::LParen | Punct::LBrace) => {
                    depth += 1;
                }
                TokenKind::Punct(Punct::Gt | Punct::RBracket | Punct::RParen | Punct::RBrace) => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::Punct(Punct::Assign) if depth == 0 => break,
                _ => {}
            }
            content.push(offset);
        }
        if content.is_empty() {
            continue;
        }

        // The deletion region: the whitespace-only gap before `where`, the
        // `where` and its content, and the whitespace-only gap after the
        // content up to the `=` or the end of the line, so the rewrite
        // leaves no double space and no trailing space (the `=` spacing
        // pass puts the signature's spacing back). A comment inside the
        // region keeps the author's spelling.
        let bytes = source.as_bytes();
        let mut region_start = token.range.start;
        while region_start > 0 && (bytes[region_start - 1] == b' ' || bytes[region_start - 1] == b'\t') {
            region_start -= 1;
        }
        let region_end = tokens[*content.last().unwrap()].range.end;
        let mut gap_end = region_end;
        while gap_end < bytes.len() && (bytes[gap_end] == b' ' || bytes[gap_end] == b'\t') {
            gap_end += 1;
        }
        let commented = lexed.trivia.iter().any(|t| {
            matches!(t.kind, TriviaKind::LineComment | TriviaKind::DocComment)
                && t.range.start < gap_end
                && region_start < t.range.end
        });
        if commented {
            continue;
        }

        // Walk back from `where` to the declaration's name: parameter
        // tokens are skipped; a declaration keyword or a `package`/`default`
        // modifier stops the walk.
        let mut depth = 0u32;
        let mut stop: Option<usize> = None;
        let mut i = index;
        while i > 0 {
            i -= 1;
            let t = &tokens[i];
            match t.kind {
                TokenKind::Keyword(Keyword::Rec | Keyword::Async | Keyword::Mut) => {}
                TokenKind::Keyword(_) => {
                    stop = Some(i);
                    break;
                }
                TokenKind::Ident if t.text(source) == "package" || t.text(source) == "default" => {
                    stop = Some(i);
                    break;
                }
                TokenKind::Punct(Punct::RParen | Punct::RBracket | Punct::RBrace | Punct::Gt) => {
                    depth += 1;
                }
                TokenKind::Punct(Punct::LParen | Punct::LBracket | Punct::LBrace | Punct::Lt) => {
                    if depth == 0 {
                        stop = Some(i);
                        break;
                    }
                    depth -= 1;
                }
                TokenKind::Ident | TokenKind::Lifetime | TokenKind::Literal => {}
                TokenKind::Punct(_) => {}
            }
        }
        let Some(stop) = stop else { continue };

        // The declaration name: skip the start keyword's modifiers, then the
        // name and its path segments (generics attach after the last one).
        let start = &tokens[stop];
        let mut j = stop + 1;
        if start.kind == TokenKind::Ident {
            // `package`/`default`: a `val` keyword follows.
            if !matches!(tokens.get(j).map(|t| &t.kind), Some(TokenKind::Keyword(Keyword::Val))) {
                continue;
            }
            j += 1;
        }
        if !matches!(
            start.kind,
            TokenKind::Keyword(
                Keyword::Let
                    | Keyword::Val
                    | Keyword::Struct
                    | Keyword::Enum
                    | Keyword::Trait
                    | Keyword::Impl
                    | Keyword::Const
                    | Keyword::Type
                    | Keyword::And
                    | Keyword::Distinct
                    | Keyword::Function
            )
        ) {
            continue;
        }
        while j < tokens.len()
            && matches!(
                tokens[j].kind,
                TokenKind::Keyword(Keyword::Rec | Keyword::Async | Keyword::Mut)
            )
        {
            j += 1;
        }
        let name = match tokens.get(j) {
            Some(t) if t.kind == TokenKind::Ident || matches!(t.kind, TokenKind::Keyword(Keyword::Next)) => t,
            _ => continue,
        };
        let mut name_end = name.range.end;
        j += 1;
        while tokens.get(j).is_some_and(|t| t.kind == TokenKind::Punct(Punct::ColonColon))
            && tokens
                .get(j + 1)
                .is_some_and(|t| t.kind == TokenKind::Ident || matches!(t.kind, TokenKind::Keyword(Keyword::Next)))
        {
            name_end = tokens[j + 1].range.end;
            j += 2;
        }

        let content_text = group_text(source, tokens, &content);
        if tokens.get(j).is_some_and(|t| t.kind == TokenKind::Punct(Punct::Lt)) {
            // An existing generics list: find its closing `>` (the lexer
            // splits `>>` into two tokens, so the scan counts nesting).
            let lt = j;
            let mut depth = 1u32;
            let mut gt: Option<usize> = None;
            let mut k = lt + 1;
            while k < tokens.len() {
                match tokens[k].kind {
                    TokenKind::Punct(Punct::Lt) => depth += 1,
                    TokenKind::Punct(Punct::Gt) => {
                        depth -= 1;
                        if depth == 0 {
                            gt = Some(k);
                            break;
                        }
                    }
                    _ => {}
                }
                k += 1;
            }
            let Some(gt) = gt else { continue };
            // A comment inside the generics list keeps the author's
            // spelling (the rebuild would eat it).
            let generics_commented = lexed.trivia.iter().any(|t| {
                matches!(t.kind, TriviaKind::LineComment | TriviaKind::DocComment)
                    && t.range.start < tokens[gt].range.end
                    && tokens[lt].range.start < t.range.end
            });
            if generics_commented {
                continue;
            }

            // Merge: a bound whose leading name matches an existing entry
            // replaces it; a bound that matches nothing is appended.
            let entry_indices: Vec<usize> = (lt + 1..gt).collect();
            let mut entries: Vec<String> = comma_groups(tokens, &entry_indices)
                .iter()
                .map(|g| group_text(source, tokens, g))
                .filter(|t| !t.trim().is_empty())
                .collect();
            let mut keys: Vec<Option<String>> = comma_groups(tokens, &entry_indices)
                .iter()
                .filter(|g| !group_text(source, tokens, g).trim().is_empty())
                .map(|g| group_key(source, tokens, g))
                .collect();
            for bg in comma_groups(tokens, &content) {
                let btext = group_text(source, tokens, &bg);
                if btext.trim().is_empty() {
                    continue;
                }
                let bkey = group_key(source, tokens, &bg);
                match bkey.as_deref().and_then(|k| keys.iter().position(|ek| ek.as_deref() == Some(k))) {
                    Some(pos) => entries[pos] = btext,
                    None => {
                        entries.push(btext);
                        keys.push(None);
                    }
                }
            }
            let rebuilt = format!("<{}>", entries.join(", "));
            edits.push((tokens[lt].range.start, tokens[gt].range.end, rebuilt));
        } else {
            // No generics list: `<content>` touches the name (D215).
            edits.push((name_end, name_end, format!("<{}>", content_text)));
        }

        // Delete the clause.
        edits.push((region_start, gap_end, String::new()));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Task 15, session 12 owns **`let … in` ↔ plain `let`** (D202/D203/D206).
///
/// A body is an **expression** when every line but the last is a `let`
/// without `mut` and the last line is an expression (D206 — purely
/// syntactic, types play no part); otherwise it is a **block**. In an
/// expression-only body every local binding uses `in` (D203); in a block,
/// `in` is written only when its body is a nested, indented region shorter
/// than the rest of the block, and a `let … in` whose body would run to the
/// end of the block becomes a plain `let` (D203).
///
/// The pass walks every `Block` node, computes its statement lines from the
/// layout events (boundary lines at the block's own depth — deeper lines
/// belong to nested blocks, continuation lines are not boundaries), applies
/// the D206 test, and edits the block's direct `LetStmt`/`Def` bindings:
///
/// - **remove `in`**: a binding with an inline `InBody` (the body continues
///   on following lines, not a nested indented `Block`) inside a block that
///   is not an expression-only body — or inside any non-body block (an
///   `if`/`for`/`while` body, D203) — loses its `in` and the whitespace
///   before it; when the `in` sits alone on its line (a multi-line binding,
///   D206), the whole line goes.
/// - **add `in`**: a binding without an `InBody` inside an expression-only
///   body gets ` in` after its last token, or `in` alone at the binding's
///   indentation when the binding spans lines (D206). An attached `in` on
///   the last line of a multi-line binding (non-canonical; the parser
///   leaves it as an error token inside the value) is removed and the lone
///   line takes its place.
///
/// Kept: a nested-region `InBody` (an indented `Block`) always keeps its
/// `in` — D203's scoped form (the `record_hit` example). Removing one whose
/// region runs to the end of the block would need the region dedented, and
/// no doc example spells that (DESIGN-Q below). A same-line `in` body
/// (`let a = e in h a`) keeps its `in` — deleting it would merge the body
/// into the binding's value. `let … else` bindings are left alone.
///
/// DESIGN-Q: a nested-region `let … in` whose region runs to the end of its
/// block is non-canonical per D203, but canonicalising it needs the region
/// dedented (the `let` line no longer opens a block once the `in` is gone).
/// The owner may want that rewrite; no doc example shows it.
fn let_in_canonicalization(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // ---- layout facts per physical line ----
    // A boundary line is one whose first token is preceded by a NEWLINE or
    // an INDENT (the indentation pass's rule); the depth recorded is the
    // number of blocks open at the line's tokens.
    let lexed = lex(source);
    let layouted = layout(&lexed);
    let mut boundary = vec![false; lexed.lines.len()];
    let mut depth = vec![0u32; lexed.lines.len()];
    let mut first_token = vec![None; lexed.lines.len()];
    let mut open = 0u32;
    let mut pending_boundary = false;
    let mut prev_line: Option<u32> = None;
    for event in &layouted.events {
        match event.kind {
            EventKind::Indent => {
                open += 1;
                pending_boundary = true;
            }
            EventKind::Dedent => open = open.saturating_sub(1),
            EventKind::Newline => pending_boundary = true,
            EventKind::Token => {
                let line = lexed.tokens[event.token as usize].line;
                if prev_line != Some(line) {
                    let index = (line - 1) as usize;
                    if index < boundary.len() {
                        boundary[index] = pending_boundary;
                        depth[index] = open;
                        first_token[index] = Some(event.token);
                    }
                    pending_boundary = false;
                }
                prev_line = Some(line);
            }
        }
    }

    // ---- every node's parent ----
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    {
        let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
        while let Some((id, parent)) = stack.pop() {
            parent_of[id as usize] = parent;
            for &c in tree.child_ids(id) {
                stack.push((c, id));
            }
        }
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    // ---- walk every Block ----
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children: Vec<u32> = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push(c);
        }
        if tree.node(id).kind != NodeKind::Block {
            continue;
        }
        let Some((block_start, block_end)) = token_span(tree, id) else {
            continue;
        };
        let first_line = line_of(source, block_start);
        let last_line = line_of(source, block_end);

        // The block's statement lines: boundary lines at the block's own
        // depth. The first boundary line in the span is the block's first
        // statement, so its depth is the block's own depth; deeper boundary
        // lines belong to nested blocks and are skipped.
        let mut stmt_lines: Vec<usize> = Vec::new();
        let mut own_depth: Option<u32> = None;
        for line in first_line..=last_line {
            let index = line - 1;
            if index >= boundary.len() || !boundary[index] {
                continue;
            }
            if own_depth.is_none() {
                own_depth = Some(depth[index]);
            }
            if own_depth == Some(depth[index]) {
                stmt_lines.push(index);
            }
        }
        if stmt_lines.is_empty() {
            continue;
        }

        // A body block is the indented body of a function, local function,
        // match arm or closure (D202); every other block is an ordinary
        // block (D203's rule applies to it directly).
        let parent = parent_of[id as usize];
        let body_block = matches!(
            tree.node(parent).kind,
            NodeKind::DefBody | NodeKind::Arm | NodeKind::Closure
        );
        let is_expression = body_block
            && is_expression_body(source, &lexed.tokens, &first_token, &stmt_lines);
        for &c in &children {
            let kind = tree.node(c).kind;
            if !matches!(kind, NodeKind::LetStmt | NodeKind::Def) {
                continue;
            }
            let binding_children: Vec<u32> = tree.child_ids(c).to_vec();
            let in_body = binding_children
                .iter()
                .copied()
                .find(|&x| tree.node(x).kind == NodeKind::InBody);
            let in_token = binding_children.iter().copied().find(|&x| {
                let n = tree.node(x);
                n.kind == NodeKind::Token && source.get(n.range.clone()) == Some("in")
            });

            match (in_token, in_body) {
                (Some(in_token), Some(in_body)) => {
                    // A nested-region body keeps its `in` (D203): the
                    // InBody node wraps an indented `Block` child.
                    let nested = tree.child_ids(in_body).iter().any(|&x| {
                        tree.node(x).kind == NodeKind::Block
                    });
                    if nested {
                        continue;
                    }
                    // The body must start on a following line; a same-line
                    // body (`let a = e in h a`) would merge into the value
                    // when the `in` is deleted. An empty InBody means the
                    // body is the rest of the enclosing body (D206), which
                    // always starts after the `in`.
                    let body_on_following_line = match token_span(tree, in_body) {
                        Some((body_start, _)) => source[tree.node(in_token).range.end..body_start].contains('\n'),
                        None => true,
                    };
                    if !body_on_following_line {
                        continue;
                    }
                    let remove = if body_block {
                        !is_expression
                    } else {
                        true
                    };
                    if remove {
                        plan_in_removal(tree, in_token, source, &mut edits);
                    }
                }
                (None, _) => {
                    // Add `in` only inside an expression-only body (D203);
                    // a `let … else` binding is left alone.
                    if !is_expression {
                        continue;
                    }
                    if binding_children.iter().copied().any(|x| {
                        let n = tree.node(x);
                        n.kind == NodeKind::Jump
                            || (n.kind == NodeKind::Token && source.get(n.range.clone()) == Some("else"))
                    }) {
                        continue;
                    }
                    plan_in_addition(tree, c, source, &mut edits);
                }
                _ => {}
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Delete one `let … in`'s `in` token. When the `in` sits alone on its line
/// (a multi-line binding, D206), the whole line goes; otherwise only the
/// `in` and the whitespace run before it.
fn plan_in_removal(
    tree: &Tree,
    in_token: u32,
    source: &str,
    edits: &mut Vec<(usize, usize, String)>,
) {
    let range = tree.node(in_token).range.clone();
    let (in_start, in_end) = (range.start, range.end);
    let line_start = source[..in_start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = source[in_end..]
        .find('\n')
        .map(|i| in_end + i)
        .unwrap_or(source.len());
    // The `in` is alone on its line when only whitespace precedes it on the
    // line (a multi-line binding's lone `in`, D206) and nothing but
    // whitespace follows it.
    let alone = source[line_start..in_start]
        .chars()
        .all(|c| c == ' ' || c == '\t')
        && source[in_end..line_end].chars().all(|c| c == ' ' || c == '\t');
    if alone {
        // The `in` line goes entirely; the newline after it goes too when
        // there is one.
        let end = if source[in_end..].starts_with('\n') {
            in_end + 1
        } else {
            in_end
        };
        edits.push((line_start, end, String::new()));
    } else {
        // Delete the `in` and the spaces/tabs before it, keeping any
        // trailing comment.
        let mut ws = in_start;
        while ws > line_start && matches!(source.as_bytes()[ws - 1], b' ' | b'\t') {
            ws -= 1;
        }
        edits.push((ws, in_end, String::new()));
    }
}

/// Insert the `in` a plain `let` binding of an expression-only body needs:
/// ` in` on the binding's last line when the binding fits on one line, or
/// `in` alone at the binding's indentation when it spans lines (D206).
fn plan_in_addition(tree: &Tree, binding: u32, source: &str, edits: &mut Vec<(usize, usize, String)>) {
    let Some((binding_start, binding_end)) = token_span(tree, binding) else {
        return;
    };
    let let_line_start = source[..binding_start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let indent = &source[let_line_start..binding_start];
    if !indent.chars().all(|c| c == ' ' || c == '\t') {
        return;
    }
    if line_of(source, binding_end) == line_of(source, binding_start) {
        edits.push((binding_end, binding_end, " in".to_string()));
    } else {
        // A multi-line binding ends with `in` alone at the indentation of
        // its `let` (D206). When the last line already carries an attached
        // `in` — the parser leaves it as an error token inside the value,
        // so the binding has no `InBody` — that `in` goes: the lone line
        // replaces it (the attached spelling is non-canonical).
        let before = &source[..binding_end];
        // `binding_end - 2` assumes the last two bytes are ASCII (`in`);
        // on soup they can land inside a multi-byte char (the fuzz found
        // `—` at the panic site), so snap to a char boundary first.
        let cut = floor_char_boundary(source, binding_end.saturating_sub(2));
        let last_line_start = source[..cut]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let attached = !source[last_line_start..cut]
            .chars()
            .all(|c| c == ' ' || c == '\t');
        let word_boundary = !before[..floor_char_boundary(before, before.len().saturating_sub(2))]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if before.ends_with("in") && attached && word_boundary {
            let mut ws = binding_end - 2;
            while ws > last_line_start && matches!(source.as_bytes()[ws - 1], b' ' | b'\t') {
                ws -= 1;
            }
            edits.push((ws, binding_end, String::new()));
        }
        edits.push((binding_end, binding_end, format!("\n{indent}in")));
    }
}

/// The 1-based line a byte offset starts on.
fn line_of(source: &str, byte: usize) -> usize {
    source[..byte].matches('\n').count() + 1
}

/// The largest offset ≤ `byte` that is a char boundary.
fn floor_char_boundary(source: &str, byte: usize) -> usize {
    let mut i = byte.min(source.len());
    while i > 0 && !source.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Is the line a plain `let` line (D202/D206: a `let` without `mut`)?
fn plain_let_line(
    tokens: &[crate::lexer::Token],
    first_token: &[Option<u32>],
    line: usize,
) -> bool {
    let Some(token_index) = first_token[line] else {
        return false;
    };
    if tokens[token_index as usize].kind != TokenKind::Keyword(Keyword::Let) {
        return false;
    }
    // `let mut` is not a plain let.
    !matches!(
        tokens.get(token_index as usize + 1).map(|t| &t.kind),
        Some(TokenKind::Keyword(Keyword::Mut))
    )
}

/// The D206 test: every statement line but the last is a plain `let`
/// without `mut`, and the last line is an expression (not a `let`, a loop,
/// a jump or an assignment).
fn is_expression_body(
    source: &str,
    tokens: &[crate::lexer::Token],
    first_token: &[Option<u32>],
    stmt_lines: &[usize],
) -> bool {
    let last = *stmt_lines.last().unwrap();
    for &line in &stmt_lines[..stmt_lines.len() - 1] {
        // A lone `in` line belongs to the binding above it (D206: "a
        // binding that spans several lines ends with `in` alone"), not to
        // the body's statements, so it does not have to be a plain `let`.
        if let Some(token_index) = first_token[line] {
            if tokens[token_index as usize].kind == TokenKind::Keyword(Keyword::In) {
                continue;
            }
        }
        if !plain_let_line(tokens, first_token, line) {
            return false;
        }
    }
    let Some(token_index) = first_token[last] else {
        return false;
    };
    let last_token = &tokens[token_index as usize];
    if matches!(
        last_token.kind,
        TokenKind::Keyword(Keyword::Let)
            | TokenKind::Keyword(Keyword::For)
            | TokenKind::Keyword(Keyword::Par)
            | TokenKind::Keyword(Keyword::While)
            | TokenKind::Keyword(Keyword::Return)
            | TokenKind::Keyword(Keyword::Next)
    ) {
        return false;
    }
    if last_token.kind == TokenKind::Ident && last_token.text(source) == "break" {
        return false;
    }
    // An assignment on the last line makes it a statement, not an expression.
    // (`stmt_lines` holds 0-based indices; `Token::line` is 1-based.)
    !tokens.iter().any(|t| {
        t.line as usize == last + 1
            && matches!(
                t.kind,
                TokenKind::Punct(Punct::Assign)
                    | TokenKind::Punct(Punct::PlusAssign)
                    | TokenKind::Punct(Punct::MinusAssign)
                    | TokenKind::Punct(Punct::StarAssign)
                    | TokenKind::Punct(Punct::SlashAssign)
                    | TokenKind::Punct(Punct::PercentAssign)
            )
    })
}

/// Pass 0: spacing around operators. Every `BinOp` and `AssignStmt` node's
/// first *token* child is its operator token (the parser opens the node just
/// before taking the operator; whitespace trivia that preceded the operator
/// lands inside the node, ahead of it), so the tree names the operator's role
/// without the formatter re-deriving precedence: a `BinOp` operator always
/// gets one space on both sides (D210), a `Prefix` operator keeps what the
/// author wrote.
///
/// A gap is rewritten only when both neighbouring tokens sit on the same line
/// and the gap holds nothing but spaces and tabs — so an operator at the end
/// of a line (its operand starts the next line) keeps the line break, and the
/// run of spaces before a trailing comment keeps its alignment.
fn operator_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let lexed = lex(source);

    // Gaps to collapse to one space: (start, end) byte ranges, disjoint.
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::BinOp && node.kind != NodeKind::AssignStmt {
            continue;
        }
        // The operator is the first token child; trivia before it (the gap
        // the formatter is about to fix) is not a token and is skipped.
        let Some(&op_child) = children.iter().find(|&&c| {
            tree.node(c).kind == NodeKind::Token
        }) else {
            continue; // a recovered fragment without a real operator
        };
        let op_range = tree.node(op_child).range.clone();
        let Some(index) = lexed
            .tokens
            .iter()
            .position(|token| token.range.start == op_range.start)
        else {
            continue;
        };
        let op = &lexed.tokens[index];
        if index > 0 {
            let prev = &lexed.tokens[index - 1];
            if prev.line == op.line {
                let gap = &source[prev.range.end..op.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    gaps.push((prev.range.end, op.range.start));
                }
            }
        }
        if index + 1 < lexed.tokens.len() {
            let next = &lexed.tokens[index + 1];
            if next.line == op.line {
                let gap = &source[op.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    gaps.push((op.range.end, next.range.start));
                }
            }
        }
    }

    if gaps.is_empty() {
        return source.to_string();
    }
    // Apply the gaps left to right; a gap that starts before the previous
    // replacement ended would overlap, which cannot happen (each operator
    // owns both of its gaps), but skip it anyway so the pass never panics.
    gaps.sort_unstable();
    let mut out = String::with_capacity(source.len() + 16);
    let mut cursor = 0;
    for (start, end) in gaps {
        if start < cursor {
            continue;
        }
        out.push_str(&source[cursor..start]);
        out.push(' ');
        cursor = end;
    }
    out.push_str(&source[cursor..]);
    out
}

/// Pass 0: spacing in match arm heads, or-patterns, closures and type
/// arrows (D141, D291, D182, D199/D215).
///
/// An arm's structural tokens are direct token children of the `Arm` node:
/// the `|` that opens it, the `when` guard keyword, the `<-` of a `select`
/// channel (a `Punct::Lt` followed by a `Punct::Minus`, two tokens), and
/// the `->` before the body. Each gets one space on both sides, except the
/// two halves of `<-`, which touch. The pattern, guard expression, channel
/// expression and body are nodes of their own, so their inner spacing is
/// other sessions' work.
///
/// Session 8 extends this to **or-patterns**: a `|` inside a tuple pattern
/// (`(.Hr | .Si | .At, [only])`) is a direct token child of the `OrPattern`
/// node, and gets the same one-space-on-both-sides spelling as an arm's
/// `|`. A top-level `| .A | .B` (no brackets) is two `Arm`s, each with its
/// own `|`, which this pass already owns — the pattern parser only opens
/// an `OrPattern` inside brackets (`parser.rs::pattern`'s depth guard).
///
/// Session 9 extends it to **closures**: a `fun` closure's `->` is a
/// direct token child of the `Closure` node too (the `function` keyword
/// closure's arms are `Arm`s already), so `fun{ x, .. }->x` gets the same
/// one-space-on-both-sides spelling as an arm's `->`.
///
/// Session 11 extends it to **type arrows**: a type's `->` is a direct
/// token child of the `TypeArrow` node (the parser opens it before taking
/// the arrow, in `parser.rs::type_inner`'s arrow chain), so every arrow in
/// a `val` line, a definition's result annotation and a type annotation
/// (`let v: u32 -> u32 = f`) gets the same one-space-on-both-sides
/// spelling.
///
/// The same constraints as operator spacing: a gap is rewritten only when
/// both neighbouring tokens sit on the same line and the gap holds nothing
/// but spaces and tabs — an `->` at the end of a line keeps its break, and
/// a gap holding a comment keeps its bytes.
fn arm_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let lexed = lex(source);
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Arm
            && tree.node(id).kind != NodeKind::OrPattern
            && tree.node(id).kind != NodeKind::Closure
            && tree.node(id).kind != NodeKind::TypeArrow
        {
            continue;
        }
        for &c in &children {
            let child = tree.node(c);
            if child.kind != NodeKind::Token {
                continue;
            }
            let t = text(&child.range);
            if t != "|" && t != "when" && t != "->" && t != "<" && t != "-" {
                continue;
            }
            let Some(index) = lexed
                .tokens
                .iter()
                .position(|token| token.range.start == child.range.start)
            else {
                continue;
            };
            let op = &lexed.tokens[index];
            if index > 0 {
                let prev = &lexed.tokens[index - 1];
                if prev.line == op.line {
                    let gap = &source[prev.range.end..op.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        // The two halves of `<-` touch (D291); everything
                        // else gets one space before it.
                        let before_is_channel =
                            t == "-" && &source[prev.range.clone()] == "<";
                        let replacement = if before_is_channel { "" } else { " " };
                        edits.push((prev.range.end, op.range.start, replacement));
                    }
                }
            }
            if index + 1 < lexed.tokens.len() {
                let next = &lexed.tokens[index + 1];
                if next.line == op.line {
                    let gap = &source[op.range.end..next.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        // `<-`: the `-` half touches the `<`. `|`, `when`,
                        // `-` and `->` get one space after them.
                        let after_is_channel =
                            t == "<" && &source[next.range.clone()] == "-";
                        let replacement = if after_is_channel {
                            ""
                        } else if matches!(t, "|" | "when" | "->" | "-") {
                            " "
                        } else {
                            continue;
                        };
                        edits.push((op.range.end, next.range.start, replacement));
                    }
                }
            }
        }
    }

    // A boundary between two arm tokens can be claimed by both (the gap
    // after `A` and the gap before `B`); dedupe by range so an edit is
    // never applied twice.
    edits.sort_unstable();
    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: spacing around commas (D145, D210). A comma gets no space before
/// it and exactly one space after it. Commas are self-describing tokens, so
/// the pass works on the lexed tokens alone, with no tree.
///
/// The same constraints as operator spacing: a gap is rewritten only when
/// both neighbouring tokens sit on the same line and the gap holds nothing
/// but spaces and tabs — a comma at the end of a line keeps its break, and a
/// gap that holds a comment keeps its bytes (so a trailing comment's
/// alignment survives).
fn comma_spacing(source: &str) -> String {
    let lexed = lex(source);
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    for (index, token) in lexed.tokens.iter().enumerate() {
        if token.kind != TokenKind::Punct(Punct::Comma) || token.multiline {
            continue;
        }
        if index > 0 {
            let prev = &lexed.tokens[index - 1];
            if prev.line == token.line && !prev.multiline {
                let gap = &source[prev.range.end..token.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    // No space before a comma.
                    edits.push((prev.range.end, token.range.start, ""));
                }
            }
        }
        if index + 1 < lexed.tokens.len() {
            let next = &lexed.tokens[index + 1];
            if next.line == token.line && !next.multiline {
                let gap = &source[token.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    // Exactly one space after a comma.
                    edits.push((token.range.end, next.range.start, " "));
                }
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: spacing around colons. The canonical spelling depends on the
/// colon's role, and the tree names the role by the colon's parent — the
/// colon is a direct token child of the node that owns it:
/// - a `val` line (`val cost : &[u8] -> usize`, D199) and a definition's
///   result annotation (`let subtotal (items: &[Item]) : Money =`, D212)
///   put **one space on both sides** of the colon;
/// - a label's colon — `~port:u16` in a parameter list or a `val` line,
///   `~port:6543` at a call (D158/D199/D216) — **touches on both sides**;
/// - every other colon — a binding's type annotation (`let n: u32`, D44),
///   a struct field, a struct-literal field, a parameter annotation
///   (`(items: Type)`, D212), a `const` item and a generics bound
///   (`<T: Bound>`) — gets **no space before it and exactly one space
///   after it**.
///
/// A label's colon is recognised by its spelling, not only by its parent:
/// when the token before the colon is an ident and the one before that is
/// `~`, the colon belongs to a label. This matters because a definition's
/// `(host, ~port:u16)` parameter group is one flat `Params` node (the
/// definition scan routes the group to `paren_group`), so the label's
/// colon has no `LabeledParam` parent there.
///
/// The same constraints as the other spacing passes: a gap is rewritten only
/// when both neighbouring tokens sit on the same line and the gap holds
/// nothing but spaces and tabs — a colon at the end of a line keeps its
/// break, and a gap holding a comment keeps its bytes. `::` is its own
/// token and is never touched.
fn colon_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let lexed = lex(source);

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let parent_kind = tree.node(id).kind;
        for &c in &children {
            let child = tree.node(c);
            if child.kind != NodeKind::Token || &tree.source[child.range.clone()] != ":" {
                continue;
            }
            let Some(index) = lexed
                .tokens
                .iter()
                .position(|token| token.range.start == child.range.start)
            else {
                continue;
            };
            // A label: `~ name` before the colon, wherever it sits.
            let is_label = index >= 2
                && lexed.tokens[index - 1].kind == TokenKind::Ident
                && lexed.tokens[index - 2].kind == TokenKind::Punct(Punct::Tilde);
            let (before, after) = if is_label {
                // `~port:u16` (D199), `~port:6543` (D158): both touch.
                ("", "")
            } else {
                match parent_kind {
                    // `val name : type` (D199) and a definition's result
                    // annotation after its parameters (D212).
                    NodeKind::ValLine | NodeKind::Def => (" ", " "),
                    // Everything else: `let n: u32` (D44), struct and
                    // literal fields, parameter annotations, `const`,
                    // `<T: Bound>`.
                    _ => ("", " "),
                }
            };
            let colon = &lexed.tokens[index];
            if index > 0 {
                let prev = &lexed.tokens[index - 1];
                if prev.line == colon.line && !prev.multiline {
                    let gap = &source[prev.range.end..child.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((prev.range.end, child.range.start, before));
                    }
                }
            }
            if index + 1 < lexed.tokens.len() {
                let next = &lexed.tokens[index + 1];
                if next.line == colon.line && !next.multiline {
                    let gap = &source[child.range.end..next.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((child.range.end, next.range.start, after));
                    }
                }
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: spacing around `=` (D44, D216). Every `=` whose role the tree
/// names by its parent — the `=` is a direct token child of the owning
/// node — gets exactly one space on both sides:
/// - a binding's value (`let n = 5`, D44) — `LetStmt`;
/// - a definition's body (`let f x = …`) — `Def`;
/// - a `const` item's value — `ConstItem`;
/// - a `type`/`distinct` alias — `TypeAlias`;
/// - a labelled parameter's default (`~port:u16 = 5432`, D216; `~(workers
///   = 4)`) — `LabeledParam`.
///
/// An `AssignStmt`'s `=` (`x = y`, `count += 1`) belongs to the operator
/// spacing pass already; `==` is its own token. The same constraints as
/// the other spacing passes: a gap is rewritten only when both neighbouring
/// tokens sit on the same line and the gap holds nothing but spaces and
/// tabs — an `=` at the end of a line (D204: the line ends in `=` opens a
/// block) keeps its break, and a gap holding a comment keeps its bytes.
fn equals_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let lexed = lex(source);

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let parent_kind = tree.node(id).kind;
        if !matches!(
            parent_kind,
            NodeKind::LetStmt
                | NodeKind::Def
                | NodeKind::ConstItem
                | NodeKind::TypeAlias
                | NodeKind::LabeledParam
        ) {
            continue;
        }
        for &c in &children {
            let child = tree.node(c);
            if child.kind != NodeKind::Token || &tree.source[child.range.clone()] != "=" {
                continue;
            }
            let Some(index) = lexed
                .tokens
                .iter()
                .position(|token| token.range.start == child.range.start)
            else {
                continue;
            };
            let eq = &lexed.tokens[index];
            if index > 0 {
                let prev = &lexed.tokens[index - 1];
                if prev.line == eq.line && !prev.multiline {
                    let gap = &source[prev.range.end..child.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((prev.range.end, child.range.start, " "));
                    }
                }
            }
            if index + 1 < lexed.tokens.len() {
                let next = &lexed.tokens[index + 1];
                if next.line == eq.line && !next.multiline {
                    let gap = &source[child.range.end..next.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((child.range.end, next.range.start, " "));
                    }
                }
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: spacing around braces (D198). Braces mean only named fields —
/// a block never uses `{` — and every named-field group gets exactly one
/// space before a `{` that is not at the start of a line, one space after
/// a `{` and one space before a `}`. This covers struct literals
/// (`Point { x: 0 }`), record updates (`{ order with status: .Pending }`),
/// record patterns (`| .Rect { width, height }`), field views
/// (`&mut self { log }`) and closure pattern parameters (`fun { x, .. }`).
/// Braces are self-describing tokens, so the pass works on the lexed
/// tokens alone, with no tree; `#{…}` is one lexer token (D302) and is
/// never touched.
///
/// The same constraints as the other spacing passes: a gap is rewritten
/// only when both neighbouring tokens sit on the same line and the gap
/// holds nothing but spaces and tabs — a brace at the end of a line keeps
/// its break, and a gap holding a comment keeps its bytes (the comment is
/// trivia, so the gap to the next real token crosses the newline and is
/// left alone).
fn brace_spacing(source: &str) -> String {
    let lexed = lex(source);
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    for (index, token) in lexed.tokens.iter().enumerate() {
        if token.multiline
            || !matches!(
                token.kind,
                TokenKind::Punct(Punct::LBrace) | TokenKind::Punct(Punct::RBrace)
            )
        {
            continue;
        }
        if index > 0 {
            let prev = &lexed.tokens[index - 1];
            if prev.line == token.line && !prev.multiline {
                let gap = &source[prev.range.end..token.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    // One space before a `{` (when it is not at the start
                    // of a line); a `}` follows its group's last token.
                    edits.push((prev.range.end, token.range.start, " "));
                }
            }
        }
        if index + 1 < lexed.tokens.len() {
            let next = &lexed.tokens[index + 1];
            // A `}` followed by a comma: the gap before the comma belongs
            // to `comma_spacing` (no space before a comma), so the brace
            // pass leaves it alone (`[Point { x: 1 }, Point { y: 2 }]`).
            // A `}` followed by a closer (`)`/`]`): nested closers group
            // and touch (`Ok (Db { handle })`).
            let owner_owns_it =
                token.kind == TokenKind::Punct(Punct::RBrace)
                    && matches!(
                        next.kind,
                        TokenKind::Punct(Punct::Comma)
                            | TokenKind::Punct(Punct::RParen)
                            | TokenKind::Punct(Punct::RBracket)
                    );
            if next.line == token.line && !next.multiline && !owner_owns_it {
                let gap = &source[token.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    // One space after a `{` and one space before a `}`
                    // (empty braces get one space too).
                    edits.push((token.range.end, next.range.start, " "));
                }
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: spacing around path separators and dots (D210).
///
/// A path's `::` touches on both sides — `sqlite::sqlite3` is written
/// touching everywhere, and the turbofish `::<T>` too. A dot touches
/// what follows: `items.len`, `else .ReadSource`, the `...` body
/// placeholder and `..` ranges are all written with the dot glued to
/// what follows.
///
/// Before a *lower-case* name a dot is a continued chain (D210: "a dot
/// after a space is a variant before an upper-case letter and a
/// continued chain before a lower-case one"), so its left side touches
/// too: `items . len` → `items.len`. Before an *upper-case* name it is
/// a variant access and the space-or-touch spelling is the
/// variant-vs-chain marker itself, so the author's left side is kept:
/// `status: .Pending`, `else .ReadSource` and `key_down(.Right)` stay as
/// written, and a chain line that starts with `.map` keeps its break
/// (the gap crosses the line anyway).
///
/// The same line-only constraints as the other spacing passes: a gap is
/// rewritten only when both neighbouring tokens sit on the same line and
/// the gap holds nothing but spaces and tabs.
fn dot_colon_spacing(source: &str) -> String {
    let lexed = lex(source);
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    for (index, token) in lexed.tokens.iter().enumerate() {
        if token.multiline {
            continue;
        }
        match token.kind {
            // `::` touches on both sides.
            TokenKind::Punct(Punct::ColonColon) => {
                if index > 0 {
                    let prev = &lexed.tokens[index - 1];
                    if prev.line == token.line && !prev.multiline {
                        let gap = &source[prev.range.end..token.range.start];
                        if gap.chars().all(|c| c == ' ' || c == '\t') {
                            edits.push((prev.range.end, token.range.start, ""));
                        }
                    }
                }
                if index + 1 < lexed.tokens.len() {
                    let next = &lexed.tokens[index + 1];
                    if next.line == token.line && !next.multiline {
                        let gap = &source[token.range.end..next.range.start];
                        if gap.chars().all(|c| c == ' ' || c == '\t') {
                            edits.push((token.range.end, next.range.start, ""));
                        }
                    }
                }
            }
            // A dot touches what follows. Its left side: a dot before a
            // lower-case name is a continued chain (D210), which touches
            // on both sides; before an upper-case name it is a variant
            // access, and the author's space-or-touch spelling is the
            // variant-vs-chain marker itself, so it is kept (`status:
            // .Pending`, `key_down(.Right)` stay as written).
            TokenKind::Punct(Punct::Dot) => {
                if index + 1 < lexed.tokens.len() {
                    let next = &lexed.tokens[index + 1];
                    // A `}` after a dot is owned by `brace_spacing`: a
                    // named-field group ends with one space before the `}`
                    // (`fun { x, .. } -> x`, `RecordPattern` alike), so
                    // the dot leaves that gap alone.
                    if next.kind != TokenKind::Punct(Punct::RBrace)
                        && next.line == token.line
                        && !next.multiline
                    {
                        let gap = &source[token.range.end..next.range.start];
                        if gap.chars().all(|c| c == ' ' || c == '\t') {
                            edits.push((token.range.end, next.range.start, ""));
                        }
                    }
                }
                if index > 0 && next_is_lower_ident(&lexed.tokens, index + 1, source) {
                    let prev = &lexed.tokens[index - 1];
                    if prev.line == token.line && !prev.multiline {
                        let gap = &source[prev.range.end..token.range.start];
                        if gap.chars().all(|c| c == ' ' || c == '\t') {
                            edits.push((prev.range.end, token.range.start, ""));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// A dot before a lower-case name is a continued chain (D210): the name
/// starts with a lower-case letter. An upper-case name (a variant) or any
/// other token keeps the author's left-side spelling.
fn next_is_lower_ident(tokens: &[crate::lexer::Token], index: usize, source: &str) -> bool {
    let Some(next) = tokens.get(index) else {
        return false;
    };
    next.kind == TokenKind::Ident
        && source[next.range.start..next.range.end]
            .chars()
            .next()
            .is_some_and(|c| c.is_lowercase())
}

/// Pass 0: spacing around the `in`, `else` and `then` keywords.
///
/// All get exactly one space on both sides: `for item in items` (D146),
/// a `let … = … in` body opener (D202/D204), `if c then a else b` and
/// `if c then` with the `then` alone (session 11: D204 — `then` is one of
/// the block-opening words). The same line-only constraints as the other
/// spacing passes: an `in`, `else` or `then` at the end of a line (D204:
/// it opens a block) keeps its break, and a gap holding a comment keeps
/// its bytes. A leading keyword on a line keeps its indent (the gap
/// crosses the line).
fn keyword_spacing(source: &str) -> String {
    let lexed = lex(source);
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    for (index, token) in lexed.tokens.iter().enumerate() {
        if token.multiline
            || !matches!(
                token.kind,
                TokenKind::Keyword(Keyword::In)
                    | TokenKind::Keyword(Keyword::Else)
                    | TokenKind::Keyword(Keyword::Then)
            )
        {
            continue;
        }
        if index > 0 {
            let prev = &lexed.tokens[index - 1];
            if prev.line == token.line && !prev.multiline {
                let gap = &source[prev.range.end..token.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    edits.push((prev.range.end, token.range.start, " "));
                }
            }
        }
        if index + 1 < lexed.tokens.len() {
            let next = &lexed.tokens[index + 1];
            if next.line == token.line && !next.multiline {
                let gap = &source[token.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    edits.push((token.range.end, next.range.start, " "));
                }
            }
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: statement-`if` line breaking (D263/D307).
///
/// A statement-level `if` (an `IfStmt` whose parent is a `Block` or the
/// `File`) with no `else` and a body of exactly one statement has one
/// canonical spelling: the `if … then` header and the statement on one line
/// when the joined line fits in 80 columns, and the header alone on its
/// line (with the statement one indent deeper) otherwise. Which side of the
/// rule a source is on depends on its width, so both directions are
/// handled: a split single-statement `if` that fits joins onto one line, and
/// a one-line `if` wider than 80 columns breaks after its `then`. Everything
/// else keeps its lines: an `if` with `else`, a multi-statement body, a
/// statement that spans lines, and a gap (or a trailing comment position)
/// that is not plain whitespace keeps its bytes.
///
/// DESIGN-Q: D307 says "whenever it fits in 80 columns" but not whether a
/// trailing comment counts toward the width; the comment after the statement
/// is counted (the joined *line* must fit), the simplest reading.
fn statement_if_lines(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // parent_of: every node's parent id (u32::MAX for the root).
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    {
        let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
        while let Some((id, parent)) = stack.pop() {
            parent_of[id as usize] = parent;
            for &c in tree.child_ids(id) {
                stack.push((c, id));
            }
        }
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children: Vec<u32> = tree.child_ids(id).to_vec();
        for &c in &children {
            stack.push(c);
        }
        if tree.node(id).kind == NodeKind::IfStmt {
            plan_statement_if(tree, &parent_of, id, source, &mut edits);
        }
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Decide one statement `if`'s edit (join or break), or nothing.
fn plan_statement_if(
    tree: &crate::tree::Tree,
    parent_of: &[u32],
    id: u32,
    source: &str,
    edits: &mut Vec<(usize, usize, String)>,
) {
    let parent = parent_of[id as usize];
    if parent == u32::MAX {
        return;
    }
    if !matches!(
        tree.node(parent).kind,
        NodeKind::Block | NodeKind::File
    ) {
        return;
    }

    // The `then` token, whether an `else` token exists, and the body child.
    let children: Vec<u32> = tree.child_ids(id).to_vec();
    let mut then_at: Option<usize> = None;
    let mut has_else = false;
    for (index, &c) in children.iter().enumerate() {
        let node = tree.node(c);
        if node.kind == NodeKind::Token {
            let text = &source[node.range.clone()];
            if text == "then" {
                then_at = Some(index);
            }
            if text == "else" {
                has_else = true;
            }
        }
    }
    let Some(then_at) = then_at else { return };
    if has_else || then_at + 1 >= children.len() {
        return;
    }
    let then_end = tree.node(children[then_at]).range.end;
    let body = tree.node(children[then_at + 1]);

    // The body child after `then`: an indented `Block` (the split spelling)
    // or a single inline expression (the one-line spelling). Its token span
    // covers the body however it is shaped — a juxtaposed call is a `Path`
    // plus a sibling `Arg` (D206), so one statement can be several nodes.
    let statement = children[then_at + 1];
    let Some((stmt_start, stmt_end)) = token_span(tree, statement) else {
        return;
    };
    let stmt_text = &source[stmt_start..stmt_end];
    if stmt_text.contains('\n') {
        return;
    }

    // The `if` token starts the statement line; its indent is whitespace.
    let if_start = tree.node(children[0]).range.start;
    let line_start = source[..if_start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let indent = &source[line_start..if_start];
    if !indent.chars().all(|c| c == ' ') {
        return;
    }
    let indent_width = indent.chars().count();

    if body.kind == NodeKind::Block {
        // Split spelling: join when the whole body sits on one physical
        // line and the joined line fits. A body whose tokens span lines (a
        // multi-statement body) never joins.
        let span_text = &source[stmt_start..stmt_end];
        if span_text.contains('\n') {
            return;
        }
        let gap = &source[then_end..stmt_start];
        if !gap
            .chars()
            .all(|c| c == ' ' || c == '\t' || c == '\n')
        {
            return;
        }
        let line_end = source[stmt_end..].find('\n').map(|i| stmt_end + i).unwrap_or(source.len());
        let trailing = &source[stmt_end..line_end];
        let width = indent_width
            + source[if_start..then_end].chars().count()
            + 1
            + span_text.chars().count()
            + trailing.chars().count();
        if width <= 80 {
            edits.push((then_end, stmt_start, " ".to_string()));
        }
    } else {
        // One-line spelling: break after `then` when the line is too wide.
        let line_end = source[stmt_end..]
            .find('\n')
            .map(|i| stmt_end + i)
            .unwrap_or(source.len());
        let width = source[line_start..line_end].chars().count();
        if width > 80 {
            // The gap between `then` and the body must be plain whitespace;
            // the new line's indent is fixed by the indentation pass (a
            // deeper line after a `then` header opens a block, D204), so
            // any extra space here works — two per indent level keeps it
            // visibly deeper before that pass runs.
            let gap = &source[then_end..stmt_start];
            if !gap.chars().all(|c| c == ' ' || c == '\t') {
                return;
            }
            edits.push((then_end, stmt_start, format!("\n{indent}  ")));
        }
    }
}

/// The byte span covered by the token leaves of a subtree (its first token
/// through its last token's end).
fn token_span(tree: &crate::tree::Tree, id: u32) -> Option<(usize, usize)> {
    let mut first: Option<usize> = None;
    let mut last: Option<usize> = None;
    let mut stack: Vec<u32> = vec![id];
    while let Some(id) = stack.pop() {
        let node = tree.node(id);
        if node.kind == NodeKind::Token {
            first = Some(first.map_or(node.range.start, |f: usize| f.min(node.range.start)));
            last = Some(last.map_or(node.range.end, |l: usize| l.max(node.range.end)));
        }
        for &c in tree.child_ids(id) {
            stack.push(c);
        }
    }
    match (first, last) {
        (Some(f), Some(l)) => Some((f, l)),
        _ => None,
    }
}

/// Pass 0: blank lines. The docs hand blank lines to the formatter
/// (`toolchain.md`, "## `nozomi fmt`") but no doc example spells a canonical
/// rule, so the simplest one is taken: a run of consecutive empty lines
/// collapses to a single empty line.
///
/// DESIGN-Q: which blank lines the canonical form wants (between top-level
/// items? around definitions?) is unanswered; the docs only say the
/// formatter owns them.
fn blank_lines(source: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut in_run = false;
    // `split('\n')` keeps the empty last piece when the source ends with a
    // newline, so `join` below restores any trailing newline exactly.
    for line in source.split('\n') {
        let empty = line.chars().all(|c| c == ' ' || c == '\t');
        if empty && in_run {
            continue;
        }
        in_run = empty;
        kept.push(line);
    }
    kept.join("\n")
}

/// Keep one edit per (start, end) range.
fn dedupe_by_range<T>(mut edits: Vec<(usize, usize, T)>) -> Vec<(usize, usize, T)> {
    edits.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fixture must format to itself: they were copied straight out
    /// of the design docs, which the formatter must leave alone.
    /// Fixtures that don't format to themselves yet under the D308–D326
    /// syntax (D326; the owner's decision, not a weakened test). Tasks 26–27
    /// empty it. The test fails if a listed fixture starts passing.
    /// `cargo run --example fixture_status` shows the current state.
    const KNOWN_FAILING: &[&str] = &[
        "calls.nz",
        "collections-and-strings.nz",
        "definitions.nz",
        "doc-performance.nz",
        "doc-ponko.nz",
        "doc-principles.nz",
        "errors-and-control-flow.nz",
        "interop.nz",
        "loops-recursion-and-closures.nz",
        "modules-and-interfaces.nz",
        "operators-and-equality.nz",
        "pipes-and-functional-style.nz",
        "traits-and-generics.nz",
        "variables-and-literals.nz",
    ];

    #[test]
    fn fixtures_format_to_themselves() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir))
            .filter_map(|entry| {
                let path = entry.expect("bad dir entry").path();
                path.extension()
                    .is_some_and(|ext| ext == "nz")
                    .then_some(path)
            })
            .collect();
        paths.sort();
        assert!(!paths.is_empty(), "no .nz fixtures found in {}", dir);

        for path in &paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let source = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {name}: {e}"));
            if KNOWN_FAILING.contains(&name.as_str()) {
                assert_ne!(
                    format(&source),
                    source,
                    "{name} now formats to itself: remove it from KNOWN_FAILING"
                );
                continue;
            }
            assert_eq!(
                format(&source),
                source,
                "{name}: does not format to itself"
            );
        }
    }

    /// `format_report` names the pass that rewrote each region and maps
    /// the region back to the original source (task 16: `nozomi check
    /// --canonical`). Each `start` points at the first differing byte —
    /// the `.iter()` of the `for` line and the ` =` of the literal's line.
    #[test]
    fn format_report_names_the_pass_that_rewrote() {
        let source = "for x in xs.iter()\nlet count = 0_u32\n";
        let (formatted, changes) = format_report(source);
        assert_eq!(formatted, "for x in xs\nlet count: u32 = 0\n");
        assert_eq!(changes.len(), 2, "unexpected: {changes:?}");
        assert_eq!(changes[0].pass, "iter_removal");
        // "for x in xs" is 11 bytes; the `.iter()` starts there.
        assert_eq!(changes[0].start, 11, "unexpected: {changes:?}");
        assert_eq!(changes[1].pass, "literal_suffix_removal");
        // Line 1 is 19 bytes; "let count" is 9 more, then ` =`.
        assert_eq!(changes[1].start, 28, "unexpected: {changes:?}");
        // The formatted output is what `format` returns.
        assert_eq!(format(source), formatted);
    }

    /// A statement-level `if` with no `else` and a single-statement body is
    /// one line whenever the joined line fits in 80 columns (D263/D307);
    /// `if let` conditions get the same spelling.
    #[test]
    fn single_statement_ifs_are_one_line_when_they_fit() {
        let split = "if verbose then\n  log \"tick\"\n";
        let one_line = "if verbose then log \"tick\"\n";
        assert_eq!(format(split), one_line);
        // Formatting is stable: the joined line stays joined.
        assert_eq!(format(one_line), one_line);

        let split_let = "if let .Shipped at = order.status then\n  notify order.id at\n";
        let one_let = "if let .Shipped at = order.status then notify order.id at\n";
        assert_eq!(format(split_let), one_let);

        // A multi-statement body never joins (D263: one statement).
        let multi = "if c then\n  a\n  b\n";
        assert_eq!(format(multi), multi);
        // An `if` with `else` keeps its two-line spelling (D263's one line
        // has no `else`).
        let with_else = "if c then\n  a\nelse\n  b\n";
        assert_eq!(format(with_else), with_else);
    }

    /// A one-line statement `if` wider than 80 columns breaks after its
    /// `then`, one indent deeper (D307: the formatter decides, so there is
    /// still one spelling).
    #[test]
    fn wide_statement_ifs_break_after_then() {
        let wide =
            "if order.is_express_and_urgent(customer) then carrier.express_fee_with_insurance(order.weight ())\n";
        let canonical =
            "if order.is_express_and_urgent(customer) then\n  carrier.express_fee_with_insurance(order.weight ())\n";
        assert_eq!(format(wide), canonical);
        // Stable: the split line no longer fits joined, so it stays split.
        assert_eq!(format(canonical), canonical);
    }

    /// A run of consecutive blank lines collapses to one. The docs hand
    /// blank lines to the formatter but no example spells the rule (a
    /// DESIGN-Q in `blank_lines`); every fixture uses at most one blank
    /// line, so they all format to themselves under it.
    #[test]
    fn blank_line_runs_collapse_to_one() {
        let bad = "let a = 1\n\n\n\nlet b = 2\n";
        let canonical = "let a = 1\n\nlet b = 2\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
        // A file without a trailing newline keeps that.
        assert_eq!(format("let a = 1\n\n\nlet b = 2"), "let a = 1\n\nlet b = 2");
    }

    /// `.iter()` is removed before iterator methods (D264) and before a
    /// `for` collection (D80/D275); a bare `xs.iter()` as a value keeps its
    /// spelling.
    #[test]
    fn iter_calls_are_removed() {
        // Before an iterator method (D264: collections offer the methods
        // directly).
        let bad = "let total = orders.iter().map(fun o -> o.price).sum()\n";
        let canonical = "let total = orders.map(fun o -> o.price).sum()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // Before a `for` collection (D275: `for … in` borrows the place).
        let bad = "for order in orders.iter()\n  notify order\n";
        let canonical = "for order in orders\n  notify order\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A chain line stays a chain after the removal.
        let bad = "let total = orders.iter()\n  .map(fun o -> o.price)\n  .sum()\n";
        let canonical = "let total = orders\n  .map(fun o -> o.price)\n  .sum()\n";
        assert_eq!(format(bad), canonical);

        // A bare `xs.iter()` bound to a name is not one of the two
        // spellings the docs list, so it stays.
        let bare = "let it = xs.iter()\n  drop it\n";
        assert_eq!(format(bare), bare);
    }

    /// `.iter_mut()` before a `for` collection becomes `&mut place` (D275);
    /// the chain spelling and a bare `xs.iter_mut()` as a value keep theirs,
    /// because the docs only spell the `for` rewrite.
    #[test]
    fn iter_mut_before_for_becomes_mut_place() {
        // The `for` collection (D275: `&mut place` borrows it mutably).
        let bad = "for item in items.iter_mut()\n  item.qty += 1\n";
        let canonical = "for item in &mut items\n  item.qty += 1\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A chain place keeps its dots (`&mut cart.items`).
        let bad = "for item in cart.items.iter_mut()\n  item.qty += 1\n";
        let canonical = "for item in &mut cart.items\n  item.qty += 1\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Before an iterator method: `.iter_mut()` is not removed there (the
        // machine list gives `.iter()` the chain case, `.iter_mut()` only
        // the `for` case), so the whole line stays.
        let chain = "let xs = items.iter_mut().map(fun i -> i.qty)\n  drop xs\n";
        assert_eq!(format(chain), chain);

        // A bare `xs.iter_mut()` used as a value stays.
        let bare = "let it = items.iter_mut()\n  drop it\n";
        assert_eq!(format(bare), bare);
    }

    /// D275: `.into_iter()` before a `for` collection becomes `move place`.
    #[test]
    fn into_iter_before_for_becomes_move_place() {
        // The `for` collection (D275: `move place` consumes it).
        let bad = "for item in orders.into_iter()\n  total += item\n";
        let canonical = "for item in move orders\n  total += item\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A chain place keeps its dots (`move cart.orders`).
        let bad = "for item in cart.orders.into_iter()\n  total += item\n";
        let canonical = "for item in move cart.orders\n  total += item\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Before an iterator method: not removed there (the machine list
        // gives `.into_iter()` only the `for` case), so the line stays.
        let chain = "let xs = orders.into_iter().map(fun o -> o.id)\n  drop xs\n";
        assert_eq!(format(chain), chain);

        // A bare `xs.into_iter()` used as a value stays.
        let bare = "let it = orders.into_iter()\n  drop it\n";
        assert_eq!(format(bare), bare);
    }

    /// `*score = 0` on a binding becomes `score = 0` (D276: a name bound
    /// through `&mut` stands for the place itself).
    #[test]
    fn deref_assign_becomes_plain() {
        // Plain assignment.
        let bad = "let mut score = 0\n*score = 1\n";
        let canonical = "let mut score = 0\nscore = 1\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // Compound assignment (D276: `count += 1`, not `*count += 1`).
        let bad = "let mut count = 0\n*count += 1\n";
        let canonical = "let mut count = 0\ncount += 1\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A spaced spelling collapses too (`* score` → `score`).
        let bad = "* score = 0\n";
        let canonical = "score = 0\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Inside a block, the `*` goes and the indentation stays.
        let bad = "let reset score =\n  *score = 0\n";
        let canonical = "let reset score =\n  score = 0\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A field target keeps its `*` (an explicit dereference of a
        // reference value, D276).
        let field = "*self.score = 0\n";
        assert_eq!(format(field), field);

        // A `*` that prefixes an expression is untouched: `*` remains for
        // reads (D276).
        let read = "let y = *x\n";
        assert_eq!(format(read), read);

        // A bare `*` on a raw pointer is rewritten like any binding (the
        // formatter cannot see types — see the DESIGN-Q above).
        let ptr = "*ptr = 0\n";
        let canonical = "ptr = 0\n";
        assert_eq!(format(ptr), canonical);
    }

    /// A literal's type suffix moves to the binding (D44: types go on the
    /// binding; suffixes like `0_u32` don't exist canonically — the second
    /// `check --canonical` example in `toolchain.md`).
    #[test]
    fn literal_suffix_moves_to_the_binding() {
        // The doc example (toolchain.md, "## Canonical Form").
        let bad = "let mut count = 0_u32\n";
        let canonical = "let mut count: u32 = 0\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // Digit separators are not suffixes (`_`-then-digit).
        let sep = "let a = 1_000\nlet b = 0b0000_1111\n";
        assert_eq!(format(sep), sep);

        // A float suffix works the same way.
        let bad = "let y = 1.5_f64\n";
        let canonical = "let y: f64 = 1.5\n";
        assert_eq!(format(bad), canonical);

        // An existing annotation stays; the suffix is only dropped (the
        // type comes from the annotation, D44).
        let annotated = "let x: u8 = 0_u32\n";
        assert_eq!(format(annotated), "let x: u8 = 0\n");

        // Not a binding's direct value: the type comes from context, so the
        // suffix is only dropped.
        let ctx = "log 0_u32\n";
        assert_eq!(format(ctx), "log 0\n");

        // Inside a block, the annotation lands on the binding and the
        // indentation stays.
        let bad = "let make =\n  let mut n = 0_u32\n  n\n";
        let canonical = "let make =\n  let mut n: u32 = 0\n  n\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// `unless c` becomes `if !c` (D38: `unless` is removed).
    #[test]
    fn unless_becomes_if_not() {
        // Inline form.
        let bad = "unless open then greet \"x\" else greet \"y\"\n";
        let canonical = "if !open then greet \"x\" else greet \"y\"\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A single-line negated condition statement.
        let bad = "unless done
  report \"still open\"
";
        let out = format(bad);
        assert!(out.contains("if !done"), "got: {out}");

        // A `.unless` member access is a name, not the construct (D34:
        // every meaning has one spelling, and `unless` as a field name is
        // that field's only spelling).
        let member = "let it = order.unless\n  log it\n";
        assert_eq!(format(member), member);
    }

    /// `match &x` becomes `match x` (D275/D78: a place after `match` is
    /// borrowed, so the shared borrow is redundant).
    #[test]
    fn match_borrow_is_removed() {
        // The redundant `&` goes; the one space stays.
        let bad = "let describe order =\n  match &order.status with\n    | .Pending -> \"waiting\"\n    | _ -> \"shipped\"\n";
        let canonical = "let describe order =\n  match order.status with\n    | .Pending -> \"waiting\"\n    | _ -> \"shipped\"\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // `&mut place` borrows the place mutably: that `&mut` is canonical.
        let mut_place = "let retry order =\n  match &mut order.status with\n    | .Failed attempts -> attempts += 1\n    | _ -> ()\n";
        assert_eq!(format(mut_place), mut_place);

        // A non-borrow prefix scrutinee is untouched.
        let prefix = "match -x with\n  | 0 -> ()\n  | _ -> ()\n";
        assert_eq!(format(prefix), prefix);
    }

    /// D259, D342: `try x.map_err(E::V)` and `try x.ok_or(E::V)` become
    /// `try x else .V`.
    #[test]
    fn map_err_and_ok_or_become_labelled_try() {
        let bad = "let x = try carrier.label_for(order).map_err(ShipError::Label)\n";
        let canonical = "let x = try carrier.label_for(order) else .Label\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        let bad = "let y = try maybe.ok_or(EchoError::Io)\n";
        let canonical = "let y = try maybe else .Io\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A bare-ident argument is a value, not a variant constructor: it
        // keeps its spelling.
        let bare = "let z = try res.map_err(handler)\n";
        assert_eq!(format(bare), bare);

        // No `try`: not the non-canonical spelling, so it stays.
        let no_try = "let w = res.map_err(E::Io)\n";
        assert_eq!(format(no_try), no_try);

        // The `else` here is the `if`'s.
        let taken = "let v = if a then try res.map_err(E::Io) else 0\n";
        assert_eq!(format(taken), taken);
    }

    /// D180: the `wrapping_add`/`wrapping_sub`/`wrapping_mul` methods are
    /// replaced by the `+%`, `-%` and `*%` operators.
    #[test]
    fn wrapping_methods_become_operators() {
        // The doc's spelling: `hash.wrapping_mul(31)` becomes `hash *% 31`.
        let bad = "let hash = hash.wrapping_mul(31)\n";
        let canonical = "let hash = hash *% 31\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        let bad = "let sum = sum.wrapping_add(byte)\n";
        let canonical = "let sum = sum +% byte\n";
        assert_eq!(format(bad), canonical);

        let bad = "let n = n.wrapping_sub(1)\n";
        let canonical = "let n = n -% 1\n";
        assert_eq!(format(bad), canonical);

        // The juxtaposed (no-paren) call form rewrites too.
        let bad = "let hash = hash.wrapping_mul 31\n";
        let canonical = "let hash = hash *% 31\n";
        assert_eq!(format(bad), canonical);

        // Chained: both members rewrite in one pass.
        let bad = "let hash = hash.wrapping_mul(2).wrapping_add(1)\n";
        let canonical = "let hash = hash *% 2 +% 1\n";
        assert_eq!(format(bad), canonical);

        // An argument that is itself a call keeps its text intact; note
        // `call_spacing` (which runs first) has already canonicalised the
        // inner call to the juxtaposed spelling.
        let bad = "let hash = hash.wrapping_mul(fib n)\n";
        let canonical = "let hash = hash *% fib n\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Soup stays: no argument, or two arguments.
        let empty = "let hash = hash.wrapping_mul()\n";
        assert_eq!(format(empty), empty);
        let two = "let hash = hash.wrapping_mul(2, 3)\n";
        assert_eq!(format(two), two);
    }

    /// Pipe canonicalisation (D138, D149, D177): a call whose first
    /// argument is a chain of calls becomes a pipe (from two levels of
    /// nesting), and a pipe of one or two steps becomes a plain call.
    #[test]
    fn pipes_are_canonical() {
        // Nested calls become a pipe: `render` receives `summarise`,
        // which receives `parse_rows` — two levels, so the pipe is
        // canonical (D138/D177).
        let bad = "let nested = render (summarise (parse_rows text))\n";
        let canonical = "let nested = text |> parse_rows |> summarise |> render\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A one-step pipe becomes a plain call (D138).
        let bad = "let single = text |> parse_rows\n";
        let canonical = "let single = parse_rows text\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A two-step pipe becomes a call with the inner call parenthesised.
        let bad = "let short = prices |> sum_all |> round_to 2\n";
        let canonical = "let short = round_to (sum_all prices) 2\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Three steps or more: the pipe is canonical (D138).
        let many = "let v = 4.0 |> 3.0 |> 2.0 |> 1.0\n";
        assert_eq!(format(many), many);

        // One level of nesting stays a call: `max`'s first argument is
        // `abs delta`, a call of depth one (D138 needs two levels).
        let one_level = "let size = max (abs delta) limit\n";
        assert_eq!(format(one_level), one_level);

        // A juxtaposed chain is not a nested call: `f a b` is one call
        // whose arguments happen to be calls (D145).
        let chain = "let v = Vec4::new 1.0 2.0 3.0 4.0\n";
        assert_eq!(format(chain), chain);

        // A `try` step keeps its pipe (D342): `path |> try read_file`
        // has a step that is not a plain call.
        let question = "let bytes = path |> try read_file |> parse_rows\n";
        assert_eq!(format(question), question);
        let first = "let rows = try read_file path |> parse_rows |> total\n";
        assert_eq!(format(first), first);

        // A pipe head that carries arguments keeps them, and the head is
        // parenthesised: `wrap (…) |> report` becomes
        // `report (wrap (…))`, which itself canonicalises to the pipe —
        // `report`'s first argument is a call (D138).
        let bad = "let out = wrap (inner x) |> report\n";
        let mid = "let out = report (wrap (inner x))\n";
        let fixed = "let out = x |> inner |> wrap |> report\n";
        assert_eq!(format(bad), mid);
        assert_eq!(format(mid), fixed);
        assert_eq!(format(fixed), fixed);

        // A call whose pipe-form head would bind differently: `+` binds
        // tighter than `|>` (D149), so the pipe is parenthesised.
        let arithmetic = "let v = total + render (summarise (parse_rows text))\n";
        let canonical = "let v = total + (text |> parse_rows |> summarise |> render)\n";
        assert_eq!(format(arithmetic), canonical);
        assert_eq!(format(canonical), canonical);

        // Extra arguments follow the outermost step.
        let bad = "let out = render (summarise (parse_rows text)) limit\n";
        let canonical = "let out = text |> parse_rows |> summarise |> render limit\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A comment after the call survives the rewrite: the span ends at
        // the argument, so the comment is not touched.
        let commented = "let nested = render (summarise (parse_rows text)) // keep\n";
        let canonical = "let nested = text |> parse_rows |> summarise |> render // keep\n";
        assert_eq!(format(commented), canonical);
        assert_eq!(format(canonical), canonical);

        // A comment inside the span keeps the author's spelling: the
        // rewrite would eat it. (Block comments are not trivia yet, so
        // this uses a line comment; see the TODO.)
        let inside = "let nested = render (parse_rows // keep\n  text)\n";
        assert_eq!(format(inside), inside);
    }

    /// **`let … in` ↔ plain `let`** (D202/D203/D206): in an expression-only
    /// body every local binding uses `in`; in a block, `in` goes when its
    /// body would run to the end of the block, and a multi-line binding
    /// ends with `in` alone at the indentation of its `let`.
    #[test]
    fn let_in_is_canonical() {
        // An expression-only body (every line but the last a plain `let`,
        // the last an expression) gets `in` on every binding (D203).
        let bad = "let load path =\n  let text = try fs::read path\n  Ok Config { port }\n";
        let canonical = "let load path =\n  let text = try fs::read path in\n  Ok Config { port }\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A `let … in` whose body runs to the end of the block is
        // non-canonical: it becomes a plain `let` (D203). The body here
        // is two calls, so the block is not an expression-only body.
        let bad = "let f x =\n  let a = x in\n  g a\n  h a\n";
        let canonical = "let f x =\n  let a = x\n  g a\n  h a\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A nested, indented region keeps its `in` (D203's record_hit):
        // the lock is released before the last line.
        let scoped = "let record_hit stats now =\n  let guard = stats.lock() in\n    guard.hits += 1\n  log::info \"hit recorded\"\n";
        assert_eq!(format(scoped), scoped);

        // A same-line `in` body stays: deleting it would merge the body
        // into the binding's value.
        let inline = "let g x =\n  let a = x in a + a\n";
        assert_eq!(format(inline), inline);

        // `let … else` is left alone (D43's unwrap-or-exit).
        let else_binding = "let tracking_url order carrier =\n  let .Shipped at = order.status else return None\n  Some carrier.track(order.id, at)\n";
        assert_eq!(format(else_binding), else_binding);

        // A local function of an expression-only body ends with `in`
        // (D202's `cost` example).
        let local_fn = "let cost s =\n  let rec find p = if fits s p then p else find (p + 1) in\n  find 1\n";
        assert_eq!(format(local_fn), local_fn);

        // A multi-line binding ends with `in` alone at the indentation of
        // its `let` (D206).
        let bad = "let f x =\n  let a =\n    g x\n    h x\n  Ok a\n";
        let canonical = "let f x =\n  let a =\n    g x\n    h x\n  in\n  Ok a\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // An attached `in` on the last line of a multi-line binding is
        // non-canonical; the lone line replaces it.
        let bad = "let f x =\n  let a =\n    g x\n    h x in\n  Ok a\n";
        let canonical = "let f x =\n  let a =\n    g x\n    h x\n  in\n  Ok a\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A word ending in `in` is not the keyword: `within` keeps its
        // binding and gets the appended ` in`.
        let word = "let f x =\n  let a = within\n  Ok a\n";
        let canonical = "let f x =\n  let a = within in\n  Ok a\n";
        assert_eq!(format(word), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// A closure whose whole body matches on its one parameter becomes
    /// `function` (D183: the one way to write such a closure, one arm per
    /// line).
    #[test]
    fn match_only_closures_become_function() {
        // The doc example (syntax-sketch.md, "Loops, Recursion and
        // Closures"): `fun slot -> match slot with …` is non-canonical and
        // the formatter writes it as `function`.
        let bad =
            "let sizes = slots.map(fun slot -> match slot with\n  | Some page -> page.len()\n  | None -> 0\n).sum()\n";
        let canonical =
            "let sizes = slots.map(function\n  | Some page -> page.len()\n  | None -> 0\n).sum()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // Deeper nesting: the arms keep their depth (D204 — the formatter
        // owns the width, not the nesting).
        let bad =
            "let f x =\n  orders.map(fun o -> match o with\n    | .Shipped -> 1\n    | .Pending -> 0\n  ).sum()\n";
        let canonical =
            "let f x =\n  orders.map(function\n    | .Shipped -> 1\n    | .Pending -> 0\n  ).sum()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A tuple parameter matches its tuple scrutinee (D186: a closure
        // parameter can be any pattern that always matches).
        let bad = "let x = pairs.map(fun (a, b) -> match (a, b) with\n  | (p, q) -> p + q\n)\n";
        let canonical = "let x = pairs.map(function\n  | (p, q) -> p + q\n)\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // `move fun` keeps its `move` (D79); the closure itself still
        // rewrites.
        let bad = "button.on_click(move fun event -> match event with\n  | .Click -> 1\n)\n";
        let canonical = "button.on_click(move function\n  | .Click -> 1\n)\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A scrutinee that is not the parameter stays (D183: the body
        // matches on its one parameter).
        let stays = "xs.map(fun slot -> match other with\n  | .A -> 1\n)\n";
        assert_eq!(format(stays), stays);

        // Arms on the same line as `with` stay: `function` opens its block
        // on the break, and the docs' example is one arm per line.
        let inline = "xs.map(fun slot -> match slot with | .A -> 1 | .B -> 2)\n";
        assert_eq!(format(inline), inline);

        // A body that is not only a match stays.
        let body = "xs.map(fun o -> o.len())\n";
        assert_eq!(format(body), body);
    }

    /// A closure that only applies an operator becomes the operator
    /// reference (D185: `fun a b -> a + b` → `(+)`).
    #[test]
    fn operator_only_closures_become_operator_refs() {
        let bad = "xs.map(fun a b -> a + b)\n";
        let canonical = "xs.map((+))\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // The doc example's shape (D185: `fold(0, (+))`); `.iter()` comes
        // off first (D264).
        let bad = "prices.iter().fold(0, fun a b -> a * b)\n";
        let canonical = "prices.fold(0, (*))\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Equality is an operator too.
        let bad = "xs.map(fun a b -> a == b)\n";
        let canonical = "xs.map((==))\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Swapped operands keep their spelling: `(−)` takes its arguments
        // in order, and there is no currying to flip them (D145).
        let swapped = "xs.map(fun a b -> b - a)\n";
        assert_eq!(format(swapped), swapped);

        // One operand is not a single operator application.
        let one = "xs.map(fun x -> x + 1)\n";
        assert_eq!(format(one), one);

        // A non-identifier operand stays.
        let operand = "xs.map(fun a b -> a + total)\n";
        assert_eq!(format(operand), operand);
    }

    /// Bad indentation width (four spaces per level) becomes two spaces per
    /// level (D198); the nesting is unchanged (D204), so the structure the
    /// layout pass computes decides the width.
    #[test]
    fn four_space_indents_become_two_spaces_per_level() {
        let bad = "\
struct Point
    x: i32
    y: i32

let origin =
    Point { x: 0, y: 0 }

if origin.x == 0 then
    true
else
    false
";
        let canonical = "\
struct Point
  x: i32
  y: i32

let origin =
  Point { x: 0, y: 0 }

if origin.x == 0 then
  true
else
  false
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Tabs in indentation are errors (D204); the formatter fixes them by
    /// emitting two spaces per level. The depth is what layout computes from
    /// the tab columns, so a consistently tab-indented file re-indents
    /// correctly.
    #[test]
    fn tabs_become_two_spaces_per_level() {
        let bad = "\
let rec sum n =
\tif n == 0 then
\t\t0
\telse
\t\tn
";
        let canonical = "\
let rec sum n =
  if n == 0 then
    0
  else
    n
";
        assert_eq!(format(bad), canonical);
    }

    /// Continuation lines keep their indent: where a call or a chain breaks
    /// is layout the formatter does not own yet, and a nested block inside
    /// brackets is re-indented only when it is a boundary line.
    #[test]
    fn continuation_lines_keep_their_indent() {
        let source = "\
let total = orders
      .filter(f)
      .sum()
while a &&
        b
  c
";
        // `.filter`/`.sum` attach as chain lines and `b` continues the
        // `while` header; only `c` is a boundary line (the body block), and
        // it is already at its depth × 2.
        assert_eq!(format(source), source);
    }

    /// A binary operator gets one space on both sides (D210), and an
    /// assignment operator too: touching and mis-spelled operators are
    /// rewritten, and the run of spaces before a trailing comment keeps its
    /// alignment (the comment is not part of the operator's spacing).
    #[test]
    fn operators_get_one_space_on_both_sides() {
        let bad = "\
let sum = a+b
let diff = a -b
let wrong = a  *  b
let bumped = count  +=1
let piped = xs|>map f
let kept = a   +   b    // trailing comment
";
        let canonical = "\
let sum = a + b
let diff = a - b
let wrong = a * b
let bumped = count += 1
let piped = map xs f
let kept = a + b    // trailing comment
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Prefix operators (`-x`, `!flag`, `&mut place`) are not binary
    /// operators, so the formatter leaves their spacing alone; the tree's
    /// `Prefix` nodes never reach the operator-spacing pass.
    #[test]
    fn prefix_operators_keep_their_spacing() {
        let source = "\
let y = -x
let z = !flag
shift (-1)
let w = &mut cart.items
";
        assert_eq!(format(source), source);
    }

    /// An operator that ends a line keeps its line break: the operand starts
    /// the next line, and the formatter does not own where lines break yet.
    #[test]
    fn operators_at_end_of_line_keep_the_break() {
        let source = "\
let total = sum xs
      + length ys
";
        assert_eq!(format(source), source);
    }

    /// Canonical call spellings (D169/D210): a free function takes its
    /// arguments juxtaposed, so a touching `(` after a name or path is
    /// rewritten (`log("hi")` → `log "hi"`, `f(a, b)` → `f a b`, `now()` →
    /// `now ()`); a parenthesised atom argument loses its parentheses after
    /// a free function and joins a method (`carrier.track (order.id)` →
    /// `carrier.track(order.id)`).
    #[test]
    fn call_spacing_is_canonical() {
        let bad = "\
log(\"hi\")
f(a, b)
now()
serve (pool.share())
carrier.track (order.id)
";
        let canonical = "\
log \"hi\"
f a b
now ()
serve pool.share()
carrier.track(order.id)
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Parentheses that carry meaning stay: around a non-atom argument
    /// (`(-1)`, `(w + 1)`, a nested juxtaposed call), around a zero-
    /// argument call's `()`, and around a parenthesised-expression callee
    /// (D210). Methods keep their touching parentheses and commas (D298).
    #[test]
    /// Parentheses around an atom are removed (D210: non-canonical).
    /// Keepers: a non-atom (`(-1)`, `(w + 1)`), a juxtaposed call inside
    /// the parens (`(foo x)`, `(Time::now ())`), empty `()` (D298) and
    /// the callee position (`(self.on_click) event`, D210).
    #[test]
    fn atom_parens_are_removed() {
        let bad = "\
let n = (42)
let t = (a.b)
let u = ( pool.share() )
let s = ('c')
let v = (-1)
let w = (w + 1)
let p = (foo x)
let q = (Time::now ())
let e = ()
(self.on_click) event
let r = (0, 1)
";
        let canonical = "\
let n = 42
let t = a.b
let u = pool.share()
let s = 'c'
let v = (-1)
let w = (w + 1)
let p = (foo x)
let q = (Time::now ())
let e = ()
(self.on_click) event
let r = (0, 1)
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    fn parens_that_carry_meaning_are_kept() {
        let source = "\
shift (-1)
let bigger = area (w + 1) h
notify order.id (Time::now ())
let text = try fs::read (try path_for user)
(self.on_click) event
let host = (env::get \"HOST\").expect(\"HOST must be set\")
let total = order.total()
let started = Time::now ()
";
        assert_eq!(format(source), source);
    }

    /// Match arm heads get canonical spacing: one space after the `|`, one
    /// space on both sides of `when` and `->`, and a touching `<-` (D291).
    /// An `->` that ends a line keeps its break (the body starts the next
    /// line), and the or-pattern `|` inside a `Pattern` node is not owned.
    #[test]
    fn match_arm_heads_get_canonical_spacing() {
        let bad = "\
match order.status with
  | .Pending->\"waiting\"
  |.Cancelled->\"x\"
  | _ when flag->\"y\"
  | () <- rx->1
  | .Shipped at ->
    log \"hi\"
    \"shipped\"
";
        let canonical = "\
match order.status with
  | .Pending -> \"waiting\"
  | .Cancelled -> \"x\"
  | _ when flag -> \"y\"
  | () <- rx -> 1
  | .Shipped at ->
    log \"hi\"
    \"shipped\"
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Commas get canonical spacing (D145): no space before a comma and
    /// exactly one space after it — in method calls, struct literals,
    /// tuples, parameter lists and turbofish generic lists alike. A comma
    /// at the end of a line keeps its break, and a trailing comment keeps
    /// its bytes. The commas inside a juxtaposed free-function call are
    /// gone before this pass runs (`call_spacing` owns them), so
    /// `f(a, b)` is a rewrite to `f a b`, not a spacing fix. Field values
    /// (`x: 0`) are owned by `colon_spacing`, not here.
    #[test]
    fn commas_get_canonical_spacing() {
        let bad = "\
let total = carrier.track(order.id,weight)
let point = Point { x:0 ,y:0 }
let pair = (1,2)
let swap (a,b) = a
let q = query::<(&mut Transform,&Velocity)>()
let broken = carrier.track(a,b,
  c)
let kept = carrier.track(a,b)   // trailing comment
let rewritten = f(a, b)
";
        let canonical = "\
let total = carrier.track(order.id, weight)
let point = Point { x: 0, y: 0 }
let pair = (1, 2)
let swap (a, b) = a
let q = query::<(&mut Transform, &Velocity)>()
let broken = carrier.track(a, b,
  c)
let kept = carrier.track(a, b)   // trailing comment
let rewritten = f a b
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Colons get canonical spacing (D44/D158/D199/D212): a `val` line's
    /// colon and a definition's result annotation get one space on both
    /// sides (`val cost :&[u8]` → `val cost : &[u8]`), a label's colon
    /// touches on both sides (`~port :u16` → `~port:u16`, `~port : 6543`
    /// → `~port:6543`), and every other colon gets no space before it and
    /// exactly one space after it (`x :i32` → `x: i32`). `::` is its own
    /// token and is never touched.
    #[test]
    fn colons_get_canonical_spacing() {
        let bad = "\
val cost :&[u8] -> usize
val new  :  u64 -> Self
let limit:u32 = 10
struct Point
  x :i32
  y:u32
let point = Point { x:0, y:1 }
let subtotal (items:&[Item]) :Money = items
let ship (host, ~port :u16) = host
let sized = connect \"db\" ~port : 6543
let v = query::<&mut Transform, &Velocity>()
";
        let canonical = "\
val cost : &[u8] -> usize
val new : u64 -> Self
let limit: u32 = 10
struct Point
  x: i32
  y: u32
let point = Point { x: 0, y: 1 }
let subtotal (items: &[Item]) : Money = items
let ship (host, ~port:u16) = host
let sized = connect \"db\" ~port:6543
let v = query::<&mut Transform, &Velocity>()
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// An or-pattern's `|` (an `OrPattern` node inside a tuple pattern,
    /// D182) gets one space on both sides — the same canonical spelling as
    /// an arm's opening `|`. A top-level `| .A | .B` is two arms (no
    /// brackets), so it needs no fix-up beyond the arm heads.
    #[test]
    fn or_pattern_pipes_get_canonical_spacing() {
        let bad = "\
let fee rate =
  match rate with
    | (.Hr|.Si|.At, [only]) when only.is_light() -> 3
    | (.Hr|.Si, _) -> 7
    | _ -> 0
";
        let canonical = "\
let fee rate =
  match rate with
    | (.Hr | .Si | .At, [only]) when only.is_light() -> 3
    | (.Hr | .Si, _) -> 7
    | _ -> 0
";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// Every `=` whose role the tree names (a binding's value, a
    /// definition's body, a `const` item, a type alias and a labelled
    /// parameter's default) gets exactly one space on both sides
    /// (D44/D216). An `=` at the end of a line keeps its break: the line
    /// ends in `=` opens a block (D204), and the body may sit on the next
    /// line.
    #[test]
    fn equals_signs_get_canonical_spacing() {
        let bad = "\
let n=5
const MAX:u32 =3
type Alias=u64
let f ~p:u16=5 = p
let g x=2
let h=
  3
";
        let canonical = "\
let n = 5
const MAX: u32 = 3
type Alias = u64
let f ~p:u16 = 5 = p
let g x = 2
let h =
  3
";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// Braces get canonical spacing (D198): one space after a `{` and
    /// before a `}` in every named-field group — struct literals, record
    /// updates, record patterns, field views and closure pattern
    /// parameters — and one space before a `{` that is not at the start of
    /// a line. Empty braces get one space too (no doc example spells them);
    /// a `}` before a comma or a closer keeps the other pass's spelling
    /// (`[Point { x: 1 }, Point { y: 2 }]`, `Ok (Db { handle })`). A brace
    /// at the end of a line keeps its break, and a gap holding a comment
    /// keeps its bytes. The closure's `->` is owned by `arm_spacing` (a
    /// `Closure`'s direct token child).
    #[test]
    fn braces_get_canonical_spacing() {
        let bad = "\
let point = Point{x:0,y:1}
let update = { order with status: .Pending }
match shape with
  | .Rect{ width, height } -> width
let click = button.on_click(fun{ x, .. }->x)
let s = Vec{ }
let kept = Point { x: 1 }   // trailing comment
let array = [Point { x: 1 },Point { y: 2 }]
let ok = Ok (Db {handle})
";
        let canonical = "\
let point = Point { x: 0, y: 1 }
let update = { order with status: .Pending }
match shape with
  | .Rect { width, height } -> width
let click = button.on_click(fun { x, .. } -> x)
let s = Vec { }
let kept = Point { x: 1 }   // trailing comment
let array = [Point { x: 1 }, Point { y: 2 }]
let ok = Ok (Db { handle })
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// A path's `::` touches on both sides and a dot touches what follows;
    /// a dot's left side keeps the author's spelling, because D210 makes
    /// the space before a dot meaningful (a variant) versus a touching
    /// dot (a continued chain).
    #[test]
    fn paths_and_dots_get_canonical_spacing() {
        let bad = "\
use std::io :: Read
let n = items . len ()
let ok = try table.get(\"port\") else .Missing \"port\"
let label = if count == 1 then \"item\" else \"items\"
";
        let canonical = "\
use std::io::Read
let n = items.len ()
let ok = try table.get(\"port\") else .Missing \"port\"
let label = if count == 1 then \"item\" else \"items\"
";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// `in` and `else` keywords get exactly one space on both sides; an
    /// `in` at the end of a line (D204: it opens a block) keeps its break.
    #[test]
    fn in_and_else_keywords_get_one_space() {
        let bad = "\
let label = if count == 1 then \"item\" else\"items\"
for i in  xs
let body = compute x in
  body * 2
";
        let canonical = "\
let label = if count == 1 then \"item\" else \"items\"
for i in xs
let body = compute x in
  body * 2
";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// The `then` keyword gets exactly one space on both sides (session
    /// 11, D204: `then` is one of the block-opening words), and a type
    /// arrow's `->` gets one space on both sides too (D199/D215: a `val`
    /// line, a definition's result annotation and a binding's type
    /// annotation all carry `TypeArrow`s). A `then` or `->` at the end of
    /// a line keeps its break, as in every other keyword pass.
    #[test]
    fn then_keywords_and_type_arrows_get_canonical_spacing() {
        let bad = "\
let rec gcd a b = if b == 0 then  a else gcd b (a % b)
let label = if count == 1 then\"item\" else \"items\"
val cost :&[u8]->usize
let subtotal (items: &[Item]) :Money->usize = items
let v: u32 -> u32 = f
val open : u32->
  Result<u32, ReadError>
";
        let canonical = "\
let rec gcd a b = if b == 0 then a else gcd b (a % b)
let label = if count == 1 then \"item\" else \"items\"
val cost : &[u8] -> usize
let subtotal (items: &[Item]) : Money -> usize = items
let v: u32 -> u32 = f
val open : u32 ->
  Result<u32, ReadError>
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// The first line of a file is a boundary even when no NEWLINE precedes
    /// it: layout's `open_first` emits only an INDENT for an indented first
    /// line, and the formatter re-indents that line like any other boundary
    /// (D198).
    #[test]
    fn indented_first_line_is_reindented() {
        // No `\`-newline here: the first line's indent is the point.
        let bad = "    let x = 1\n    if x then\n      true\n";
        let canonical = "  let x = 1\n  if x then\n    true\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }

    /// `Option<T>` becomes `T?` in a type (D140: "`T?` is the one spelling
    /// of `Option<T>`"). Declaration names, expression paths and path
    /// segments keep their spelling; a reference to an option is `&(User?)`
    /// (D140); nested `Option`s reach their fixed point in one `format`
    /// call.
    #[test]
    fn optional_types_become_question_marks() {
        // A binding annotation (D140: `fn find(id: u64): User?`).
        let bad = "let x: Option<User> = None\n";
        let canonical = "let x: User? = None\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A `val` line's return type.
        let bad = "val find : u64 -> Option<User>\n";
        let canonical = "val find : u64 -> User?\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A struct field.
        let bad = "struct S\n  x: Option<User>\n";
        let canonical = "struct S\n  x: User?\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A parameter annotation (the `Params` group is flat tokens).
        let bad = "let f (x: Option<User>) = x\n";
        let canonical = "let f (x: User?) = x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A labelled parameter's type (`~port:u16?`, D216).
        let bad = "let f (~port:Option<u16>) = f\n";
        let canonical = "let f (~port:u16?) = f\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A `const` item's type.
        let bad = "const MAX: Option<u8> = None\n";
        let canonical = "const MAX: u8? = None\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A `type` alias's right-hand side.
        let bad = "type Friends = Option<User>\n";
        let canonical = "type Friends = User?\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // An array element type.
        let bad = "let xs: [Option<u8>] = []\n";
        let canonical = "let xs: [u8?] = []\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A tuple argument: its comma sits inside `(`, so the list has one
        // argument — the `Option<T>` shape.
        let bad = "let t: Option<(A, B)> = x\n";
        let canonical = "let t: (A, B)? = x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Nested generics: the inner `Option` is a flat `<`…`>` inside the
        // outer `Generics` list.
        let bad = "let v: Vector<Option<u32>> = []\n";
        let canonical = "let v: Vector<u32?> = []\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A reference to an option is `&(User?)` (D140: the reference stays
        // outside the option); `&mut` and `*mut` too.
        let bad = "let a: &Option<User> = x\n";
        let canonical = "let a: &(User?) = x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        let bad = "let b: &mut Option<u8> = x\n";
        let canonical = "let b: &mut (u8?) = x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        let bad = "let c: *mut Option<u8> = x\n";
        let canonical = "let c: *mut (u8?) = x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Nested `Option`s reach their fixed point `u32??` in one call: one
        // round rewrites the outermost `Option`, the next round the inner
        // one (the first round's edit overlaps the inner one and skips it).
        let bad = "let e: Option<Option<u32>> = None\n";
        let canonical = "let e: u32?? = None\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A comment after the list is outside the rewritten span, so it does
        // not keep the author's spelling.
        let bad = "let w: Option<User> // keep\n = None\n";
        let canonical = "let w: User? // keep\n = None\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Kept: a top-level comma (`Option<A, B>`) is not the `Option<T>`
        // shape.
        let two = "let g: Option<A, B> = x\n";
        assert_eq!(format(two), two);

        // Kept: an expression path is not a type (D140: "Option<User> in a
        // type").
        let expr = "let y = Option<User>\n";
        assert_eq!(format(expr), expr);

        // Kept: a declaration name (D140 rewrites the type, not the name).
        let name = "struct Option<T>\n  x: T\n";
        assert_eq!(format(name), name);
        let alias = "type Option<T> = T\n";
        assert_eq!(format(alias), alias);

        // Kept: `::` before `Option` is a path segment (`std::Option<User>`
        // keeps its path — DESIGN-Q).
        let path = "let j: std::Option<User> = None\n";
        assert_eq!(format(path), path);

        // Kept: a line comment inside the span keeps the author's spelling
        // (the rewrite would eat it).
        let comment = "let x: Option<User // why\n> = None\n";
        assert_eq!(format(comment), comment);
    }

    /// D41/D215: trait bounds are inline `<T: Bound>` after the name, so a
    /// `where` clause is the non-canonical spelling and moves into the angle
    /// brackets.
    #[test]
    fn where_clauses_move_into_angle_brackets() {
        // A definition without existing generics: the clause moves into
        // angle brackets after the name, and the spacing is normalised by
        // the later passes.
        let bad = "let largest shapes where T : Shape =\n  shapes[0]\n";
        let canonical = "let largest<T: Shape> shapes =\n  shapes[0]\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A definition with existing generics: a bound whose name matches an
        // entry replaces it.
        let bad = "let largest<T> shapes where T : Shape =\n  shapes[0]\n";
        let canonical = "let largest<T: Shape> shapes =\n  shapes[0]\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A bound that matches nothing is appended.
        let bad = "let pair<T> a b where U : Ord =\n  a\n";
        let canonical = "let pair<T, U: Ord> a b =\n  a\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Several bounds at once.
        let bad = "let f x where T : Shape, U : Ord =\n  x\n";
        let canonical = "let f<T: Shape, U: Ord> x =\n  x\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A `val` line's clause (the line ends there — no `=`).
        let bad = "val largest : &[T] -> &T? where T : Shape\n";
        let canonical = "val largest<T: Shape> : &[T] -> &T?\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // An item header's clause opens its indented body (D204).
        let bad = "struct Wrapper where T : Shape\n  inner: T\n";
        let canonical = "struct Wrapper<T: Shape>\n  inner: T\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // Kept: `.where` is a member access, `where::foo` a path segment,
        // and a `where` in the name position is the declaration's name.
        let member = "let n = foo.where\n";
        assert_eq!(format(member), member);
        let path = "let n = where::foo\n";
        assert_eq!(format(path), path);
        let name = "let where x =\n  x\n";
        assert_eq!(format(name), name);

        // Kept: a bare `where` with no bound stays.
        let bare = "let f x where =\n  x\n";
        assert_eq!(format(bare), bare);

        // A comment after the `=` is outside the rewritten region, so the
        // rewrite applies and the comment stays.
        let comment = "let f x where T : Shape = // why\n  x\n";
        assert_eq!(format(comment), "let f<T: Shape> x = // why\n  x\n");
        assert_eq!(format("let f<T: Shape> x = // why\n  x\n"), "let f<T: Shape> x = // why\n  x\n");
    }

    /// A read-only borrow is not written at the call (D256): a written `&`
    /// on an argument is removed, `&mut` is always written, and a `&` that
    /// is not an argument keeps its spelling.
    #[test]
    fn read_only_argument_borrows_are_removed() {
        // D256's own example: the call borrows without writing `&`.
        let bad = "report &order carrier\n";
        let canonical = "report order carrier\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // The spaced spelling: the gap is consumed, never a double space.
        let spaced = "report & order carrier\n";
        assert_eq!(format(spaced), canonical);

        // `&mut` is always written — at the call and in any position.
        let mut_call = "apply_discount &mut order 10\n";
        assert_eq!(format(mut_call), mut_call);
        let mut_paren = "apply_discount(&mut order, 10)\n";
        assert_eq!(format(mut_paren), "apply_discount &mut order 10\n");

        // A parenthesised call: call_spacing juxtaposes first, then the `&`
        // goes (D169 + D256).
        let paren = "f(&x, y)\n";
        assert_eq!(format(paren), "f x y\n");
        assert_eq!(format("f x y\n"), "f x y\n");

        // A method keeps its parentheses (D298) and loses its `&`.
        let method = "carrier.label_for(&order)\n";
        assert_eq!(format(method), "carrier.label_for(order)\n");
        assert_eq!(format("carrier.label_for(order)\n"), "carrier.label_for(order)\n");

        // A parenthesised argument: the `&` goes, then the parentheses
        // around the atom go (D210) — `serve order`.
        let paren_arg = "serve (&order)\n";
        assert_eq!(format(paren_arg), "serve order\n");
        assert_eq!(format("serve order\n"), "serve order\n");

        // A `&` nested in an argument expression is still at the call.
        let nested = "f(a, &b)\n";
        assert_eq!(format(nested), "f a b\n");

        // Kept: a `&` that is not an argument — a binding's value, a
        // `&self` receiver and a `for` collection — keeps its spelling.
        let value = "let y = &x\n";
        assert_eq!(format(value), value);
        let receiver = "let total &self =\n  x\n";
        assert_eq!(format(receiver), receiver);
        let for_place = "for item in &mut orders\n  log item\n";
        assert_eq!(format(for_place), for_place);

        // A comment in the gap between `&` and the operand keeps its bytes
        // (the rewrite would eat it); only the `&` token goes. The gap holds
        // a line break too, which also keeps its bytes. (A block comment
        // cannot show this — `/* … */` is unstable under `format` on its
        // own, session 15's note — so this uses a line comment.)
        let comment = "report & // why\n  order\n";
        assert_eq!(format(comment), "report  // why\n  order\n");
        assert_eq!(format("report  // why\n  order\n"), "report  // why\n  order\n");

        // A `match` scrutinee inside an argument loses its `&` the same way
        // as the bare `match &x` case (match_borrow_removal owns that one);
        // call_spacing juxtaposes the call first, parens included.
        let match_arg = "f(match &x with\n  .A -> 1\n)\n";
        assert_eq!(format(match_arg), "f match x with\n  .A -> 1\n");
        assert_eq!(
            format("f match x with\n  .A -> 1\n"),
            "f match x with\n  .A -> 1\n"
        );
    }

    /// Task 15, session 18: `Status::Pending` becomes `.Pending` wherever
    /// that resolves (D257). The guard is file-local: the enum must be
    /// declared in the same file, carry the variant, and be the only enum
    /// in the file carrying it.
    #[test]
    fn variant_paths_become_dot_variants() {
        let decl = "enum Status\n  | Pending\n  | Shipped Time\n";

        // D257's own example: `.Pending` resolves to the one enum in scope.
        let bad = format!("{decl}\nlet fallback = Status::Pending\n");
        let canonical = format!("{decl}\nlet fallback = .Pending\n");
        assert_eq!(format(&bad), canonical);
        assert_eq!(format(&canonical), canonical); // stable

        // The spaced `::` spelling: the gap is consumed, never a double
        // space before the dot.
        let spaced = format!("{decl}\nlet fallback = Status :: Pending\n");
        assert_eq!(format(&spaced), canonical);

        // A field assignment keeps the canonical `.Pending` (D176: the
        // field's type decides; D257 removes the need to write it).
        let assign = format!("{decl}\norder.status = Status::Pending\n");
        assert_eq!(
            format(&assign),
            format!("{decl}\norder.status = .Pending\n")
        );

        // Kept: two enums in the file declare the variant — `.Queued`
        // would error naming both, so the path picks one (the
        // matching.nz shape, D257).
        let two = "enum Job\n  | Queued\nenum Ticket\n  | Queued\nlet state = Job::Queued\n";
        assert_eq!(format(two), two);

        // Kept: no enum in the file declares the variant — `.V` would not
        // resolve, and the path is the only spelling.
        let undeclared = "let state = Job::Queued\n";
        assert_eq!(format(undeclared), undeclared);

        // Kept: a qualified path and a member chain keep their spelling
        // (the guard wants exactly the three tokens `E`, `::`, `V`).
        let qualified = format!("{decl}\nlet x = order::Status::Pending\n");
        assert_eq!(format(&qualified), qualified);
        let chained = format!("{decl}\nlet n = Status::Pending.len()\n");
        assert_eq!(format(&chained), chained);

        // Kept: `Self::Pending` — `Self` names the impl's type, not a
        // declared enum.
        let self_path = format!("{decl}\nimpl Status\n  let go &self = Self::Pending\n");
        assert_eq!(format(&self_path), self_path);

        // Kept: a comment in the gap keeps its bytes (the rewrite would
        // eat it). A block comment cannot show this — `/* … */` splits
        // under `format` (task 19, session 15's note) — so this uses a
        // line comment: the parser's `::` loop runs over tokens, so the
        // path stays whole across the comment and the newline.
        let commented = format!("{decl}\nlet fallback = Status // why\n  :: Pending\n");
        // The rewrite keeps its bytes, and `dot_colon_spacing` still
        // touches the `::` to what follows (session 10).
        let commented_canonical =
            format!("{decl}\nlet fallback = Status // why\n  ::Pending\n");
        assert_eq!(format(&commented), commented_canonical);
        assert_eq!(format(&commented_canonical), commented_canonical);

        // Kept: a `use`-imported enum — the file cannot see its variants,
        // so uniqueness is unknown.
        let imported = "use crate::order::Status\nlet fallback = Status::Pending\n";
        assert_eq!(format(imported), imported);

        // Kept: a type parameter's constant (`T::IS_COPY`) is not a
        // variant of any declared enum. The `if` joins to one line
        // (D263/D307) — that is `statement_if_lines`, not this pass.
        let tconst = "if T::IS_COPY then\n  x\n";
        assert_eq!(format(tconst), "if T::IS_COPY then x\n");
        assert_eq!(format("if T::IS_COPY then x\n"), "if T::IS_COPY then x\n");
    }

    /// D278: `Box::new` around a recursive enum's payload is removed —
    /// the allocation is written once, in the enum (D77's amendment).
    #[test]
    fn box_new_around_recursive_payload_is_removed() {
        let decl = "enum Expr\n  | Num i64\n  | Add Box<Expr> Box<Expr>\n";

        // A payload value in parens: the `Box::new` goes and the parens
        // stay — `.Num 1` is a call (Variant + Arg), not an atom (D210).
        let bad = format!("{decl}\nlet x = Box::new (.Num 1)\n");
        let canonical = format!("{decl}\nlet x = (.Num 1)\n");
        assert_eq!(format(&bad), canonical);
        assert_eq!(format(&canonical), canonical); // stable

        // A juxtaposed payload: the whole `Box::new` goes away.
        let bad = format!("{decl}\nlet y = Box::new build\n");
        let canonical = format!("{decl}\nlet y = build\n");
        assert_eq!(format(&bad), canonical);
        assert_eq!(format(&canonical), canonical); // stable

        // A touching call is juxtaposed by `call_spacing` first, then the
        // `Box::new` is removed.
        let touching = format!("{decl}\nlet z = Box::new(5)\n");
        assert_eq!(format(&touching), format!("{decl}\nlet z = 5\n"));

        // Parens around an atom go afterwards (D210): `Box::new (5)` →
        // `(5)` → `5`.
        let atom = format!("{decl}\nlet w = Box::new (5)\n");
        assert_eq!(format(&atom), format!("{decl}\nlet w = 5\n"));

        // Kept: the file declares no recursive enum — `Box::new` is a std
        // allocation there (D278 amends D77 for enum payloads only).
        let plain = "let n = Box::new 5\n";
        assert_eq!(format(plain), plain);

        // Kept: an enum whose payload is `Box` of *another* type is not
        // recursive (the guard wants the enum's own name inside the
        // `Box<…>`).
        let other =
            "enum Tree\n  | Leaf\n  | Node Vector<Box<Expr>>\nlet t = Box::new 5\n";
        assert_eq!(format(other), other);

        // A block comment does not guard the rewrite: `/* … */` is not
        // trivia (task 19), so the gap check sees tokens and `Box::new`
        // goes; the comment's own spacing is the spacing passes' work.
        let block_comment = format!("{decl}\nlet c = Box::new (* keep *) (.Num 1)\n");
        assert_eq!(
            format(&block_comment),
            format!("{decl}\nlet c = (* keep * ) (.Num 1)\n")
        );
        let block_canonical = format!("{decl}\nlet c = (* keep * ) (.Num 1)\n");
        assert_eq!(format(&block_canonical), block_canonical); // stable
        // A line comment in the gap: `(.Num 1)` on the deeper line is a
        // separate statement (layout), so the `Box::new` has no argument
        // and keeps its spelling; the indent rewrite is the indentation
        // pass's own work.
        let line_commented = format!("{decl}\nlet c = Box::new // why\n  (.Num 1)\n");
        let line_canonical = format!("{decl}\nlet c = Box::new // why\n(.Num 1)\n");
        assert_eq!(format(&line_commented), line_canonical);
        assert_eq!(format(&line_canonical), line_canonical); // stable
    }

    /// A `.into()` on a binding whose annotation names the target becomes
    /// `Target::from x` (D45: conversions name their target; D44: the type
    /// goes on the binding — the annotation is the only place the formatter
    /// can see it).
    #[test]
    fn into_calls_become_target_from() {
        // A statement binding: the annotation is the target.
        let bad = "let x: String = y.into()\n";
        let canonical = "let x: String = String::from y\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // A lower-case primitive target (syntax-sketch: `u32::from initial`
        // — the conversion names its target).
        let bad = "let code: u32 = initial.into()\n";
        let canonical = "let code: u32 = u32::from initial\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // `mut` bindings and an operand chain (the insert goes before the
        // operand's first token, session 17's lesson).
        let bad = "let mut name: String = self.raw.into()\n";
        let canonical = "let mut name: String = String::from self.raw\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A definition's return annotation and a `const` item carry the
        // target the same way. The definition's result annotation keeps its
        // ` : ` spacing (D212).
        let bad = "let f x: String = y.into()\nconst X: String = z.into()\n";
        let canonical =
            "let f x : String = String::from y\nconst X: String = String::from z\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // An impl binding.
        let impl_bad = "impl Order\n  let name &self: String = self.raw.into()\n";
        let impl_canonical =
            "impl Order\n  let name &self : String = String::from self.raw\n";
        assert_eq!(format(impl_bad), impl_canonical);
        assert_eq!(format(impl_canonical), impl_canonical);

        // The juxtaposed spaced form (D206: `y.into ()` is `y.into` plus an
        // empty `Arg` sibling; `call_spacing` leaves it alone) and the
        // spaced dot (`y . into()`, whose gap the rewrite consumes).
        let spaced = "let x: String = y.into ()\n";
        assert_eq!(format(spaced), "let x: String = String::from y\n");
        let dot_gap = "let x: String = y . into()\n";
        assert_eq!(format(dot_gap), "let x: String = String::from y\n");

        // The rewrite composes with the other canonicalisation passes: the
        // result stays the binding's value in a binop, and `let_in` adds
        // the `in` (D203).
        let binop = "let x: String = y.into() + 1\n";
        assert_eq!(format(binop), "let x: String = String::from y + 1\n");
        let block = "let f x =\n  let a: String = y.into()\n  Ok a\n";
        assert_eq!(
            format(block),
            "let f x =\n  let a: String = String::from y in\n  Ok a\n"
        );

        // Kept: no annotation (the target comes from inference, which the
        // formatter cannot see), a generics annotation (a `Generics` node
        // is not one token), an optional annotation (`String?` — two
        // tokens) and a call argument (the parameter type is in the
        // `.nzi`).
        let stays =
            "let x = y.into()\nlet a: Vector<u32> = b.into()\nlet c: Option<String> = d.into()\npush (e.into ())\n";
        let kept =
            "let x = y.into()\nlet a: Vector<u32> = b.into()\nlet c: String? = d.into()\npush (e.into ())\n";
        assert_eq!(format(stays), kept);
        assert_eq!(format(kept), kept); // stable

        // A multi-line value (a Block, D204) keeps its spelling, like
        // `literal_suffix_removal`.
        let multiline = "let x: String =\n  y.into()\n";
        assert_eq!(format(multiline), multiline);

        // A comment keeps the author's spelling: inside the `()` or in the
        // operand→dot gap (the rewrite would eat it).
        let comment = "let x: String = y.into( # keep )\n";
        assert_eq!(format(comment), comment);
        let gap = "let x: String = y # keep\n.into()\n";
        assert_eq!(format(gap), gap);

        // `.try_from()` is not in the machine list: the docs spell no
        // non-canonical form for it, so it keeps its spelling.
        let try_from = "let x: String = y.try_from()\n";
        assert_eq!(format(try_from), try_from);
    }

    #[test]
    fn rc_clones_become_shares() {
        // An annotation-bound name (D82: `Rc`/`Arc` don't implement
        // `Clone`, so `.clone()` on one is the reference-count `.share()`).
        let bad = "let texture: Arc<Texture> = load ()\nlet r = texture.clone()\n";
        let canonical = "let texture: Arc<Texture> = load ()\nlet r = texture.share()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical); // stable

        // An `Rc::new` value (syntax-sketch: `let clicks = Rc::new (…)`).
        let bad = "let clicks = Rc::new (Cell::new 0)\nlet c = clicks.clone()\n";
        let canonical = "let clicks = Rc::new (Cell::new 0)\nlet c = clicks.share()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // A `mut` binding and an `Rc` annotation.
        let bad = "let mut tc: Rc<Cell> = make ()\nlet d = tc.clone()\n";
        let canonical = "let mut tc: Rc<Cell> = make ()\nlet d = tc.share()\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);

        // The juxtaposed spaced form (D206: `tc.clone ()` is `tc.clone`
        // plus an empty `Arg` sibling; `call_spacing` leaves it alone).
        let spaced = "let texture: Arc<Texture> = load ()\nlet r = texture.clone ()\n";
        let spaced_canonical =
            "let texture: Arc<Texture> = load ()\nlet r = texture.share ()\n";
        assert_eq!(format(spaced), spaced_canonical);
        assert_eq!(format(spaced_canonical), spaced_canonical);

        // Kept: a deep copy on another name (D81: `pixels.clone()`), a
        // name the file does not bind to an `Rc`/`Arc`, and a file without
        // one at all — the fixtures' spellings.
        let stays =
            "let pixels_copy = pixels.clone()     // deep copy\nlet r = texture.clone()\n";
        let kept =
            "let pixels_copy = pixels.clone()     // deep copy\nlet r = texture.clone()\n";
        assert_eq!(format(stays), kept);
        assert_eq!(format(kept), kept); // stable

        // Kept: a receiver chain or field — the formatter cannot see the
        // field's type (DESIGN-Q).
        let chain =
            "let texture: Arc<Texture> = load ()\nlet r = self.texture.clone()\n";
        assert_eq!(format(chain), chain);

        // Kept: a `.clone()` with an argument, and a comment inside the
        // `()` (the rewrite would eat it).
        let with_arg = "let texture: Arc<Texture> = load ()\nlet r = texture.clone(1)\n";
        assert_eq!(format(with_arg), with_arg);
        let comment = "let texture: Arc<Texture> = load ()\nlet r = texture.clone( # keep )\n";
        assert_eq!(format(comment), comment);
    }
}

