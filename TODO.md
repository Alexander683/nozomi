# Tasks

Take the first unchecked task. Do only that one (see AGENTS.md).

State on 2026-12-24, night (by Claude, at the owner's request): programs can
have several files, and the standard library has begun, in Nozomi, in `std/`.
The owner said on this day that Claude may write the library too, which
relaxes rule 12 of AGENTS.md for work they ask for.
`link.rs` reads the files of `mod` lines, gives items their full names, and
joins everything into one `File`; `Sources::locate` turns a span back into a
file. `std/*.nz` is built into the compiler and read only when a program uses
it. `Set`, `Json`, `Math` and `Random` need no `use`; `Heap` and `Deque` do;
`vector.nz`, `string.nz`, `map.nz` and `option.nz` add methods to the built-in
types. Comments in `std/` say only what the name and the code don't.
Also new: bounds on an `impl`; `m[k].push x` starts a new entry (D267);
`.Variant` waits for its type when several enums have it; `main` takes a
`Vector` of arguments; `nozomi run` keeps what a function did to a number or an
enum through `&mut` (it was lost before). A program in several files is tested
by a folder in `tests/modules/`.
`in` stays only on one line or before a deeper block (D344).
Interface files work (D157): `link.rs` reads `order.nzi` next to `order.nz`,
copies the types of its `val` lines onto the functions, and reports what
doesn't match (`interface-mismatch`) or isn't listed (`private`). Private
fields and methods are the checker's (`File::interfaces`). The library's docs
live in `std/*.nzi`. Tests: `tests/modules/bank`, `tests/module-errors`.
Gaps: a program's own `struct Box` runs but doesn't build, with a message that
doesn't say the name is taken; `package val` counts as public, because
there is only one package; lifetimes, `async` and field views in a `val` line
are refused; `nozomi interface` (a draft `.nzi`) isn't there; `use Rust.…`
is refused; a function that returns `&mut` to a number, a variant or a tuple
builds but is refused by `nozomi run`, whose numbers can't be lent.
`nozomi build` uses the Map in `std/core/map.nz`: `lower.rs` (`core_map`) turns
map operations into calls of it, and `rust.rs` (`map_glue`) adds what loops
need. `nozomi run` keeps its own (`builtins.rs`), for speed, and
`tests/programs/map_stress.nz` compares the two. Next: `Vector`, then
`String` on top of it; both are still Rust (`runtime.rs`).
`tests/native/stack.nz` is a first Vector on `Block`; what is left is
literals, patterns, slices, loops, `par for` and the `items_` functions, which
all expect Rust's `Vec`.
Raw memory (D345, D346): pointers are built in, `std/block.nz` is written on
them, and the checker reports `needs-unsafe`. `nozomi run` has pointers into
`Intrinsics.alloc`, but not `Ptr.from_mut` and `Ptr.from_ref`, and refuses a
program's own `impl Drop`; such programs are tested in `tests/native/`.
The formatter was brought up to the current syntax: its layout pass follows the
compiler's, its operator table is right, D322 ended the pipe rewrite, and
`tests/format.rs` checks that it accepts, keeps the meaning of, and settles on
every file in `std/` and `tests/`. `std/` is formatted.

State on 2026-12-24, last (by Claude, at the owner's request): `par for`
runs on real threads in `nozomi build` (D68, D100) and `Atomic<T>` exists
(D131, D343: integers and `bool` only, checked by the checker).
`nz::par_for` in `runtime.rs` starts scoped threads for each loop, as
many as the computer has cores, and they take pieces of the work until none is
left; a `par for` inside another runs in place. The shared pool of D100/D292
isn't there yet. `break`, `next`, `return`, `fail` and `try` that would leave
the loop are `jump-in-par-for`; changing a shared variable is `data-race`, found
by the checker, or while lowering when it goes through a function. Gaps:
`nozomi run` runs the items one at a time and doesn't see a race that goes
through a function; `build` has no `par for` over a user's own iterator; The rest is above.

State on 2026-12-24, later (by Claude, at the owner's request): `try`
replaces `?` (D342) in both parsers, the formatter, the checker's messages,
the test programs and the fixtures. `NodeKind::Question` is now
`NodeKind::Try`. `let Ok n = …` parses as a pattern in `nozomi_syntax` (it
was read as a function named `Ok`). Gap: `async` and tasks don't exist yet.

State on 2026-12-24 (by Claude, at the owner's request): `nozomi build
file.nz [-o program] [--debug] [--rust]` makes a native program through
generated Rust (D341); it needs `rustc`. In `crates/nozomi_compiler`:
`lower.rs` turns the checked program into the typed core (`core.rs`: one
copy of a function per set of types, every borrow, copy and move written
out, borrow modes of private functions inferred per D196), `rust.rs` prints
the core as Rust and turns `rustc`'s ownership errors into Nozomi errors at
the Nozomi line, `runtime.rs` is included in every built program, and
`build.rs` runs it all. Tests: `tests/native.rs` builds every program in
`tests/programs/` and expects the interpreter's output, and
`tests/ownership-errors/` holds programs that must not build.
Known gaps: `nozomi run` and `nozomi types` don't check ownership, so they
accept programs `build` rejects, and after `let b = a` the interpreter shares
the value instead of moving it. What the backend can't do yet is reported as
`unsupported`. Error messages point to `nozomi explain`, which doesn't exist.
`runtime.rs` has Rust stand-ins for the standard library, like
`builtins.rs`; the owner's std replaces both.

State on 2026-12-17, later (by Claude, at the owner's request): a second
crate, `crates/nozomi_compiler`, is the walking skeleton of `nozomi run`:
its own layout pass and a parser to an AST (`parse.rs`, `ast.rs`), and a
tree-walking interpreter (`eval.rs`, `value.rs`, `builtins.rs`). Every doc
fixture parses to an AST with no errors (`tests/fixtures_parse.rs`), and
the programs in `tests/programs/` (each `x.nz` with `x.out`, `x.err` or
`x.args`) must run and print what they should (`tests/programs.rs`).
`nozomi run file.nz [args]`, `nozomi ast file.nz` and `nozomi tokens
file.nz` use it. A type checker (`check.rs`) runs before every program:
OCaml-style inference over the module (D87, D211, D261), no default integer
type (D24), `match` exhaustiveness with the missing case, typed holes, and
the integer type of each operation passed to the interpreter so a `u8`
traps at 256. `nozomi types file.nz` prints its errors; bad programs and
their expected errors are in `tests/type-errors/` (`x.nz` with `x.expect`).
Traits: `val` lines (top level and in traits), default methods, bounds
on type parameters (`<T: Shape>`, rigid inside the function, checked at
each call), impls checked against their trait, `==` needs `Eq`, `<` an
order (floats have one; `sort` and `max` need `Ord`, which floats lack),
`#{x}` needs `Display`, `deriving` counts as an impl. Not checked yet:
`.nzi` files, supertraits, associated types, `dyn`, borrows, lifetimes. The lossless tree in `nozomi_syntax` stays the formatter's;
the compiler doesn't use it yet. Don't change `nozomi_compiler` from a task
in this list unless the task names it; `scripts/test.sh` runs its tests, so
rule 2 already protects them.

State on 2026-12-17 (owner's decision): the owner accepted a new surface
syntax, D308–D326 at the end of `../docs/design/decisions.md` (dot paths and
capitalised modules, methods called by juxtaposition, no `()` on calls
without arguments, leading-dot chains, `for mut`, `fail`, `deriving`, format
specs, tagged strings, `main` takes the command line, shadowing, `.name`
shorthand, `_` partial application, `|> .method`, `>>`). D326 reopens M0:
the design docs were rewritten into the new syntax, and every doc block must
again parse and format to itself. Nozomi compiles natively, not to Rust
(D324). Task 18 was dropped; tasks 21–27 move the front end to the new
syntax. Read D308–D326 and `../docs/research/ux-polish.md` Parts 1–2
before any of them.

Earlier state (2026-12-12): M0's acceptance tests were two thirds met —
every doc block parsed and formatted to itself (tasks 8/9/12) and
5.09–5.15M lines/sec (task 13). Tasks 14–18 were added to close M0.

- Task 21 done (2026-12-17, by Claude at the owner's request): fixtures
  regenerated from the current docs by script (one per `##` section of the
  syntax sketch, `doc-*.nz` per design page; compiler-output blocks and
  `// error` lines skipped; `doc-decisions.nz` kept). Two lists hold what
  doesn't pass yet: `KNOWN_FAILING` in `tests/fixtures.rs` (parse, 11
  fixtures, each commented with the construct and task) and in
  `format.rs` (format-to-itself, 14 fixtures). `dump_trees` no longer
  includes fixtures. `cargo run --example fixture_status` prints both
  states per fixture. Most parse failures are `for mut` (D312),
  `deriving` (D314) and `fail` (D313), task 23. Some doc blocks show a
  non-canonical spelling on purpose (`// non-canonical` comments); those
  fixtures can only format to themselves once those lines are replaced
  with the canonical form, as the old fixtures did by hand.

- Task 17 done: **fuzz harness** `crates/nozomi_syntax/examples/fuzz.rs`.
  Takes seed + iteration count; xorshift64 (the `tests/mutations.rs`
  pattern, copied — examples can't use the test module). Half the
  iterations mutate a random fixture (1–4 delete/duplicate/swap/insert
  byte-range mutations), half are token soup over the lexer's alphabet
  (the `parser::tests::random_token_soup_never_panics` vocabulary plus
  `*%`, 1–6 lines with random 0–8-space indentation). Each input runs
  `parse` (lex → layout → parse) and `format` under `catch_unwind`,
  checks `to_text() == input` and `format(format(x)) == format(x)`;
  progress every 10%, a reason histogram, and the first failure printed
  with a **shrink** (drop lines, then tokens, while it still fails) so
  task 18's fix sessions get a minimal reproducer. Exit 1 when any
  failure was seen. `timeout 60 cargo run --release --example fuzz --
  1 100000` finishes in ~41 s.
  **Findings for task 18:** seeds 1/2/7/99 × 100 000 iterations each:
  ~5.7–5.9k failures every time, and **every failure is "format is not
  idempotent" — zero panics, zero lossless failures** (the lexer, layout
  and parser survive all the soup). Shrunk reproducer (seed 1,
  iteration 30): `"-\n   while \n        > && + , val . then enum\n"` —
  `format` leaves the `while` line at its original 3-space indent
  (continuation lines keep their indent) but re-indents the body line to
  depth×2 = 2 spaces; re-parsing sees 2 < 3, so `while` no longer opens
  a block and the body dedents to 0. The indentation pass's depth model
  and the "continuations keep their indent" rule diverge on mutated
  soup — task 18's sessions must decide whether that is a formatter bug
  or inherent, and fix per crash found.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 16 done: **`nozomi check --canonical`**. `format.rs` gained the
  reporting machinery: the layout tail of `format` was extracted as a named
  pass `indentation`, the 32-pass pipeline became a `PASSES` table
  (name + `fn(&str) -> String`), and `format_report(source) -> (String,
  Vec<CanonicalChange>)` runs the passes one by one, LCS-diffs consecutive
  versions on lines (`diff_regions`, whole-line regions), and maps each
  region's boundaries back to the original source through every earlier
  pass's diff (`invert_point`, composed in reverse; `start` is the first
  differing byte inside the region — the report points at the rewrite, not
  at the line's start; a point inside a changed region lands on the
  region's old start, points outside shift by the length delta). Overlapping
  regions from different passes merge into one, keeping the first pass's
  name. `format` is now `format_report(source).0`. Two bugs found by the
  tests (rule 6, evidence beats thinking): an open diff region's ends at
  loop exit must be the last offsets (`old_starts[n]`, `new_starts[m]`),
  not the current line indices — a replacement region came out with the
  new end at the region's start; and `invert_point`'s shift underflows in
  usize when a region grows (an insertion), so it works in `isize`.
  `main.rs`: `--canonical` is stripped before the subcommand match (it is
  ignored by `fmt`); canonical mode prints the parse errors **and** one
  `file:line:column: error[non-canonical]: `<pass>` rewrote this region`
  line per region, exiting 1 if either is non-empty (decision: CI wants
  both; the formatter formats broken code too). Fixture
  `check-noncanonical.nz`; tests `canonical_file_exits_zero_with_no_output`
  (check-good.nz is canonical),
  `non_canonical_file_exits_one_and_reports_regions` (exactly two lines:
  `iter_removal` at 1:20 — the `.iter()` — and `literal_suffix_removal`
  at 3:10 — the ` =` of `0_u32`; the canonical line 2 reports nothing) and
  `canonical_mode_also_reports_parse_errors`. New unit test
  `format_report_names_the_pass_that_rewrote`. Suite 97/97.
  **Note for the next session:** `scripts/test.sh check::` matches **0**
  tests — integration-test names carry no `check::` prefix (cargo filters
  match the fn name only), so that completion command is vacuous; run the
  full suite (`scripts/test.sh`) to cover `crates/nozomi/tests/check.rs`.
  Next: task 17 — the fuzz harness (`crates/nozomi_syntax/examples/fuzz.rs`).

- Task 15, session 21 done: **`.clone()` on an `Rc` → `.share()`** (D82 —
  `Rc`/`Arc` don't implement `Clone`, so `.clone()` on one is the
  reference-count `.share()`). `rc_clone_removal` in `format.rs`, run
  after `variant_path_removal` and before `where_clause_removal`. The
  formatter cannot see types, so the guard is file-local (the D256/D278
  precedent): pass 1 collects every name bound to an `Rc`/`Arc` in the
  file — a `LetStmt` whose annotation opens an `Rc`/`Arc` generics list
  (`let texture: Arc<Texture>` — the annotation's real children are the
  token and a `Generics` node, verified via `dump_trees`) or whose value is
  an `Rc::new`/`Arc::new` path (the `Box::new` guard's three-token shape);
  pass 2 renames the `clone` token to `share` on a `Member` whose tokens
  are exactly `.` `clone`, whose empty `()` has one of `into_removal`'s two
  shapes (touching `Arg` inside the `Member`; juxtaposed spaced `Arg`
  sibling of the `Path`, D206), and whose `Path`'s first non-trivia child
  is a single Token in the collected set with the `Member` as the next
  non-trivia child. The edit is a token-range rename only, so gaps and
  comments survive and the pass is idempotent. Kept: a deep copy on another
  name (`pixels.clone()`, D81) and a file without an `Rc`/`Arc` binding;
  a receiver chain or field (`self.texture.clone()` — the formatter cannot
  see the field's type, DESIGN-Q); `.clone()` with an argument or a comment
  inside the `()`; a `.nzi` parameter type. New test
  `rc_clones_become_shares` (incl. stability for every kept and rewritten
  shape). Suite 93/93. No fixture changed — the fixtures' `.clone()`s are
  on names the files do not bind to `Rc`/`Arc`.
  **Task 15 is now closed:** the three remaining machine rewrites are all
  `.nzi`-dependent and skipped with reasons — labelled arguments in
  declaration order (the declaration order is in the `.nzi` val line),
  annotation deletion on a function with a `val` line (the `val` line is in
  the `.nzi`), and a default written in the `.nz` moved to its `val` line
  (cross-file). `nozomi fmt` formats one file, so the formatter cannot see
  them; they belong to `nozomi fix`/the compiler, which has the declarations.
  DESIGN-Q added under Open Questions: does a `.clone()` on a field or
  chain whose element type is an `Rc`/`Arc` keep its spelling?
  Next: task 16 — `nozomi check --canonical`.

- Task 15, session 20 done: **`.into()` → `Target::from x`** (D45 —
  conversions name their target; D44 — the type goes on the binding, so
  the annotation is the only place the formatter can see the target).
  `into_removal` in `format.rs`, run after `literal_suffix_removal` and
  before `optional_type_removal`. It finds every `Member` whose tokens
  are exactly `.` `into` whose parent `Path` holds it as its last
  non-trivia child, with an operand before it; the owner must be a
  `LetStmt`, a `Def` (through its `DefBody`) or a `ConstItem`, whose
  annotation is exactly one token starting with an ASCII letter
  (`String`, `u32`). It inserts `Target::from ` before the operand's
  first non-trivia child (session 17's lesson) and deletes the `Member`
  with its leading gap and its `()`. Two `()` shapes: the touching form's
  `()` is an `Arg` inside the `Member`; the juxtaposed spaced form's
  (D206) is an empty `Arg` sibling of the `Path` — wrapped in
  `Path`/`Parens`, so `empty_arg` walks the `Arg` for exactly the tokens
  `(` `)`. Results: `let x: String = y.into()` → `let x: String =
  String::from y`, `u32::from initial`, `String::from self.raw` (operand
  chain), `let f x : String = …` (the ` : ` is D212's result-annotation
  spacing, pre-existing), `const X: String = …`, an impl binding, `y.into
  ()` and `y . into()` both → canonical, and composition with `let_in`
  (`let a: String = String::from y in`). Kept: no annotation (inference),
  a generics annotation (`Vector<u32>` — a `Generics` node is not one
  token), an optional annotation (`String?` — two tokens), a call
  argument (the parameter type is in the `.nzi`), a multi-line Block value
  (D204, like `literal_suffix_removal`), a comment inside the `()` or in
  the operand→dot gap, and `.try_from()` (not in the machine list — the
  docs spell no non-canonical form for it). New test
  `into_calls_become_target_from` (incl. stability for every kept and
  rewritten shape). Suite 92/92. DESIGN-Q left in the pass and under Open
  Questions: does a `.into()` whose target is not the binding's annotation
  keep its spelling? Remaining machine rewrites, still unowned (4):
  `.clone()` on an `Rc` → `.share()` (D82 — needs a type/scope answer),
  labelled arguments in declaration order (needs the declaration),
  annotation deletion and default move (both need the `.nzi`
  declaration). Next: task 15, session 21 — `.clone()` on an `Rc` →
  `.share()` is next on the list, but like `Box::new` it needs a
  type/scope answer the formatter cannot see; the alternative is to close
  task 15 by skipping the four with reasons if the owner agrees.

- Task 15, session 19 done: **`Box::new` around a recursive enum's payload
  is removed** (D278 — the allocation is written once, in the enum; D77's
  amendment). `box_new_removal` in `format.rs`, run after `call_spacing`
  and `call_borrow_removal` and before `atom_paren_removal`, so a touching
  `Box::new(x)` is already juxtaposed and `Box::new (5)` becomes `(5)` and
  then `5` (D210). One guard, two walks: pass 1 finds a recursive enum —
  an `EnumItem` whose `EnumVariant` carries the tokens `Box`, `<`, the
  enum's own name, `>` in a row (D182 payloads are flat tokens inside the
  `EnumVariant`, no `Type` node — verified via `dump_trees`, whose source
  list gained a `Box::new` example permanently); when the file has one,
  pass 2 removes every `Box::new` Path (exactly the three tokens `Box`,
  `::`, `new` — the same guard as `variant_path_removal`) whose next
  non-trivia sibling is an `Arg`, replacing `[Box::new .. argument]` with
  "". The argument's effective start is its first non-trivia child
  (session 17's lesson). Results: `Box::new (.Num 1)` → `(.Num 1)` (the
  parens stay — `.Num 1` is a call, not an atom), `Box::new build` →
  `build`, `Box::new(5)` → `5`. Kept: a file without a recursive enum
  (D278 amends D77 for enum payloads only), an enum whose payload is
  `Box` of *another* type (`Vector<Box<Expr>>` in `Tree` — the guard wants
  the enum's own name), and a line comment in the gap (the deeper argument
  line becomes a separate statement, so there is no `Arg` sibling).
  Evidence: a block comment does not guard — `/* … */` is not trivia
  (task 19) — so `Box::new (* keep *) (.Num 1)` → `(* keep * ) (.Num 1)`.
  New test `box_new_around_recursive_payload_is_removed` (incl. stability
  for every kept and rewritten shape). Suite 91/91. DESIGN-Q left in the
  pass and under Open Questions: does a `Box::new` around a non-payload
  value keep its spelling once the file declares a recursive enum? The
  formatter cannot see types, so the guard removes every `Box::new` in the
  file (the D256 syntactic-guard precedent).
  Remaining machine rewrites, still unowned (5): `.into()` → `Target::from
  x` (needs the target type), `.clone()` on an `Rc` → `.share()` (D82 —
  needs a type/scope answer), labelled arguments in declaration order
  (needs the declaration), annotation deletion and default move (both need
  the `.nzi` declaration). Next: task 15, session 20 — `.into()` →
  `Target::from x` is the closest: a binding's type annotation is in the
  tree (`let x: String = y.into()` could become `String::from y`), but
  check whether the docs want the target only from the annotation.

- Task 15, session 18 done: **`Status::Pending` → `.Pending` wherever
  that resolves** (D257 — `.V` works everywhere; it resolves to the one
  enum in scope with a variant of that name, and when two enums do, the
  error names both and the path picks one, so the path form is canonical
  there). `variant_path_removal` in `format.rs`, run after
  `optional_type_removal` and before `where_clause_removal` — and after
  `labelled_question_removal` (session 5), because `.map_err(E::V)?` →
  `? .V` needs the `E::V` path shape intact first. The formatter cannot
  see the whole scope, so the guard is file-local: walk the tree, collect
  every `EnumItem`'s name (the token after `enum`) and its variant names
  (the token after each `|`, D182) into a variant → enum-names map; a
  `Path` whose non-trivia children are exactly the three tokens `E`, `::`,
  `V` — both names starting upper-case (PascalCase, D16/D182) — is
  rewritten to `.V` (replace `E::` with `.`) exactly when the map holds
  one enum named `E` carrying `V`. The gap between the tokens must be
  whitespace on one line (the rewrite would eat a comment or a line
  break). Kept, with reasons: an undeclared variant (`Job::Queued` when
  Job and Ticket both carry it — matching.nz keeps its path; `T::IS_COPY`;
  `sqlite::SQLITE_OK` whose first segment is lower-case), a qualified
  path, a member chain or a generics list (the guard wants exactly three
  tokens), `Self::Pending` (`Self` is not a declared enum), a `use`-
  imported enum (its variants are invisible in this file), and D65's bare
  `Some`/`None`/`Ok`/`Err` are not special-cased (the formatter cannot
  tell which enum is the built-in one). New test
  `variant_paths_become_dot_variants` (incl. stability, the spaced `::`
  form, and the comment-in-gap case — a line comment, since `/* … */`
  splits under `format`; the comment case's canonical form ends `::Pending`
  because `dot_colon_spacing` still touches the `::`). Suite 90/90.
  Remaining machine rewrites, still unowned (6): `.into()` → `Target::from
  x` (needs the target type), `Box::new` around a recursive payload (D278
  — a payload declared `Box<T>` where `T` is the enum itself), `.clone()`
  on an `Rc` → `.share()` (D82 — needs a type/scope answer), labelled
  arguments in declaration order (needs the declaration), annotation
  deletion and default move (both need the `.nzi` declaration). Next:
  task 15, session 19 — `Box::new` around a recursive enum's payload is
  the closest (reuses this session's EnumItem/EnumVariant walk).

- Task 15, session 17 done: **`&` on a read-only argument** (D256 —
  "A written `&` on a read-only argument is non-canonical, and the formatter
  removes it"). `call_borrow_removal` in `format.rs`, run right after
  `call_spacing` and before `atom_paren_removal`. It walks the tree with an
  "inside an argument" flag (on at an `Arg` node, staying on for its whole
  subtree, so a `&` anywhere inside a call's argument is found — juxtaposed
  argument, paren call, nested expression, labelled argument value) and
  removes every `Prefix` whose operator is `&` and whose next non-trivia
  token is not `mut` (`&mut` is always written): `report &order carrier` →
  `report order carrier`, `f(&x, y)` → `f x y`, `carrier.label_for(&order)`
  → `carrier.label_for(order)` (a method keeps its parens, D298),
  `serve (&order)` → `serve order` (the parens around an atom go afterwards,
  D210). Kept: `&mut` in any position, a `&self` receiver (a `Receiver` node,
  not a `Prefix`), a `&` that is not an argument — `let y = &x`, a `for`
  collection, a `match` scrutinee outside an argument — and a comment or line
  break in the gap (bytes kept). **Key tree fact (rule 6 lesson):** the
  whitespace between `&` and the operand is a Trivia child *inside* the
  operand's `Path`, so the operand's range starts at the whitespace — the
  edit's end must be the operand's **first non-trivia child's start**, else
  `& order` leaves ` order` and a double space (found by the test failing;
  fixed with the effective-start lookup). The formatter cannot see types, but
  D256 makes the rule syntactic: a written `&` at the call is a read-only
  borrow by definition (the mutable one is written `&mut`), so no DESIGN-Q.
  Fixture `traits-and-generics.nz` held `dyn &circle` — now `dyn circle` with
  a comment naming D256 (session 5's knock-on precedent). A block comment
  cannot show the comment guard (session 15's instability note — `/* … */`
  splits under `format`), so the test uses a line comment. New test
  `read_only_argument_borrows_are_removed` (incl. stability). Suite 89/89.
  Remaining machine rewrites, still unowned (7): `.into()` → `Target::from x`,
  `Box::new` around a recursive payload (D278), `.clone()` on an `Rc` →
  `.share()` (D82), labelled arguments in declaration order,
  `Status::Pending` → `.Pending` wherever that resolves (D176/D257),
  annotation deletion and default move (both need the `.nzi` declaration).
  Next: task 15, session 18 — all seven left are type-, scope- or
  declaration-dependent; `Status::Pending` → `.Pending` is the closest
  (D257: `.V` resolves to the one enum in scope with a variant of that name —
  check whether a syntactic guard suffices, e.g. an upper-case path whose
  second segment is a variant-shaped name, else skip with a reason).
  Found bug (task 20): `match_borrow_removal` has the same gap bug —
  `match & x` (spaced) formats to `match  x`, because the gap is inside the
  operand's Path; its test only covers the touching form.

- Task 15, session 16 done: **`where` clause → angle brackets** (D41/D215 —
  "Inline `<T: Trait>` only. No `where` clauses"). `where_clause_removal`
  in `format.rs`, run after `optional_type_removal`. A `where` ident after a
  declaration's parameters opens a clause that runs up to the `=` that opens
  the body (D204) or to the end of the `where` line (a `val` line or an item
  header ends there); the clause moves into angle brackets after the
  declaration's name (`let f x where T: Shape =` → `let f<T: Shape> x =`).
  The whitespace-only gaps around the clause are consumed, so the `=`
  spacing pass puts the signature's spacing back and no double or trailing
  space is left. When the name has an existing generics list the bounds merge
  into it: a bound whose leading name matches an entry replaces that entry
  (`f<T> where T: Shape` → `f<T: Shape>`), a bound that matches nothing is
  appended (`f<T> where U: Ord` → `f<T, U: Ord>`). Kept: `.where` (member
  access), `where::foo` (path segment), a `where` in the name position
  (`let where x =`), a bare `where` with no bound, and a comment inside the
  clause or inside the generics list. `rec`/`async`/`mut` modifiers are
  skipped when walking back to the name. New test
  `where_clauses_move_into_angle_brackets`. Suite 88/88. Note: a `where`
  clause on its own line after a binding (`let f x\nwhere T: Shape = 1`)
  leaves the `= 1` on the next line — lossless but odd; the clause belongs
  to the signature line above.
  Remaining machine rewrites, still unowned (8): `.into()` →
  `Target::from x`, `&` on a read-only argument (D256), `Box::new` around a
  recursive payload (D278), `.clone()` on an `Rc` → `.share()` (D82),
  labelled arguments in declaration order, `Status::Pending` → `.Pending`
  wherever that resolves (D176/D257), annotation deletion and default move
  (both need the `.nzi` declaration). Next: task 15, session 17 — the `&`
  on a read-only call argument (D256) is the next purely syntactic one; the
  `.nzi`-dependent ones wait for declarations.

- Task 15, session 15 done: **`Option<User>` → `User?`** (D140).
  `optional_type_removal` in `format.rs`, run after `literal_suffix_removal`.
  Every `Option` ident that opens a generics list in a type position (binding
  annotation, `val` line, struct field, parameter / labelled-parameter type,
  `const` item, `type` alias, array element) becomes `T?`; a flat list inside
  `Vector<Option<u32>>` or a `Params` group is rewritten too. The pass reruns
  until stable, so nested `Option<Option<u32>>` reaches `u32??` in one `format`
  call. A reference to an option is parenthesised: `&Option<User>` →
  `&(User?)` (D140), and `&mut` / `*mut` too. Kept: a declaration name
  (`struct Option<T>`, `type Option<T> = T`), an expression path (`let y =
  Option<User>`), a path segment (`std::Option<User>` — DESIGN-Q), a
  top-level comma (`Option<A, B>`), and a comment inside the span. New test
  `optional_types_become_question_marks`. Suite 87/87. **Block comments are
  unstable under `format` on their own** (`/*` lexes as `/` `*` tokens that
  `operator_spacing` spaces out — `/* keep */User?` formats differently on
  two runs), so no test covers a block comment; that is task 19's territory.
  Remaining machine rewrites, still unowned: `Status::Pending` → `.Pending`
  wherever that resolves, out-of-order labelled arguments and annotation
  deletion / default move (need the `.nzi` declaration), `Box::new` around a
  recursive payload (D278), `.clone()` on an `Rc` → `.share()` (D82), `.into()`
  → `Target::from x`, `where` → angle brackets, `&` on a read-only argument.
  Next: task 15, session 16 — `where` → angle brackets is the next syntactic
  one; `Status::Pending` → `.Pending` needs to know what it resolves to.

- Task 15, session 14 done: **the closure rewrites** (D183/D185).
  `closure_canonicalization` in `format.rs`, run after `match_borrow_removal`.
  1. **D183 — match-only closure → `function`:** `fun slot -> match slot
     with` → `function`, the arms following indented (the indentation pass
     owns their width; `function` opens a block, D204). Guard: the closure's
     first token is `fun` (a `move fun`/`async fun` wraps the `fun` Closure
     in an outer one — the inner still rewrites, giving `move function` /
     `async function`; DESIGN-Q), exactly one `Param`/`Params` parameter,
     the body is exactly one MatchExpr (possibly Path-wrapped — the parser
     wraps every atom in a Path), the MatchExpr's shape is `match` + one
     scrutinee + `with` + one Block of only Arms, the scrutinee's token text
     equals the parameter's (so a tuple pattern `(a, b)` matches its tuple
     scrutinee, D186), and the first arm starts on its own line (D183's
     example is one arm per line; same-line arms stay). A comment inside the
     span keeps the author's spelling.
  2. **D185 — operator-only closure → `(op)`:** `fun a b -> a + b` → `(+)`.
     Guard: exactly two `Param` parameters, each one identifier token; the
     body is exactly `Path(param1)` + `BinOp(<op>, Path(param2))` with the
     operands equal to the parameters in order — a swapped pair (`fun a b
     -> b - a`) keeps its spelling (DESIGN-Q), and a one-operand closure
     (`fun x -> x + 1`) is not a single operator application.
  **Parser fix:** `operator_ref_ahead` (parser.rs) accepted only `+ - * /
  %`; `(==)` parsed as Parens + BinOp, so operator_spacing spelled it
  `( == )`. It now accepts every operator `binop_prec` accepts (D185: "the
  other built-in operators"), so `(==)`, `(|>)`, `(&&)`, `(<)` are
  OperatorRefs. Fixture `operators-and-equality.nz` held the non-canonical
  `prices.fold(0, fun a b -> a + b)` — updated to the canonical `(+)`
  spelling with the comment describing the rule instead of the mapping.
  New tests `match_only_closures_become_function` and
  `operator_only_closures_become_operator_refs` (each checks stability;
  deeper nesting keeps its depth, D204). Suite 86/86.
  Remaining machine rewrites, still unowned: `Option<User>` → `User?`
  (D140), `Status::Pending` → `.Pending` wherever that resolves, out-of-order
  labelled arguments and annotation deletion / default move (need the `.nzi`
  declaration), `Box::new` around a recursive payload (D278), `.clone()` on
  an `Rc` → `.share()` (D82), `.into()` → `Target::from x`, `where` → angle
  brackets, `&` on a read-only argument. Typed/skip: pipes, `let … in`,
  closures (both done here), `.iter()`, `.iter_mut()`, `.into_iter()`,
  `*%`, `? .V`, atom parens, literal suffix, `*score = 0`, `unless`,
  `match &x`, operator refs done. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.
  Next: task 15, session 15 — `Option<User>` → `User?` (D140) is the next
  simplest syntactic one; `where` → angle brackets is also syntactic.

- Task 15, session 13 done: **`let … in` ↔ plain `let`** (D202/D203/D206 —
  session 12's interrupted pass, finished). `let_in_canonicalization`
  (`format.rs`) adds `in` to every binding of an expression-only body:
  single-line bindings get ` in` appended; a multi-line binding gets `in`
  alone at the `let`'s indentation (D206), and an attached `in` on the
  value's last line (non-canonical; the parser leaves it as an error token
  inside the value) is removed and the lone line replaces it. It removes
  `in` whose body runs to the block end, keeps nested-region `InBody`s
  (D203) and same-line `in` bodies, and skips `let … else` (D43). The
  DESIGN-Q (dedenting a nested-region `let … in` whose region runs to the
  block end) is kept — no doc example shows the dedent. Fixture
  `errors-and-control-flow.nz` updated to canonical spellings. Parser fix
  (D259): `x ? .Variant payload` keeps the payload inside the `Question`
  (it escaped as a sibling of the `LetStmt`), so `? .Missing "port"`
  formats as `? .Missing "port" in`. New test `let_in_is_canonical`
  (`format.rs`); throwaway `examples/probe*.rs` deleted. Suite 84/84.
  `stash@{0}` consumed (its two files taken). Next rewrite of task 15:
  unowned candidates from "## Canonical Form" (`toolchain.md`) include
  `Option<User>` → `User?`, out-of-order labelled arguments, `Status::Pending`
  → `.Pending`, `Box::new` around a recursive enum's payload, `.clone()` on
  an `Rc` → `.share()`, and closures that only match or only apply an
  operator.

- Task 15, session 11 done: **pipe canonicalization** (D138/D149/D177 —
  nested calls become pipes; one-step pipes and one-level pipes become
  plain calls). New `pipe_canonicalization` in `format.rs`, run after
  `atom_paren_removal`, before `iter_removal`. Both directions:
  1. **Nested calls → pipe:** a call whose first argument is a `Parens`
     group, whose callee is name-shaped, and whose groups nest two deep or
     more (`render (summarise (parse_rows text))`) → `text |> parse_rows
     |> summarise |> render`. The outermost callee is appended as the last
     `|> callee`; extra arguments after the step (siblings past the first
     argument, stopping at `,` `)` `]` `}`) follow the pipe output
     (`render (…) limit` → `… |> render limit`).
  2. **Pipe → call:** a run of pipes whose head is one atom/path (it may
     carry its own trailing arguments — the walk-back skips `Arg`s and the
     head keeps them parenthesised) and whose steps have name callees with
     juxtaposed arguments → nested calls; a one-step pipe → a plain call
     (`text |> parse_rows` → `parse_rows text`); a `?` step keeps the pipe
     (Question is not an `Arg`; D146/D170). A run of three pipes or more
     stays a pipe (D138: canonical from two levels of nesting).
  Guards: a comment inside the rewritten span keeps the author's spelling
  (the rewrite would eat it); the output is parenthesised when the sibling
  before the callee is arithmetic-ish (`* / % +% -% + - << >> ^` — D149:
  `|>` binds looser than arithmetic).
  **Key tree fact (rule 6 lesson):** a juxtaposed chain `f a b` parses as
  `f` plus one `Arg` whose content is `[Path(a), Arg(b)]` — flat arguments
  (D145), not nested calls. So the pass requires the first argument to be a
  `Parens` group, and every further level must be a group too — a bare
  argument is the pipe's head, not a callee (`ask primary question` passes
  both to `ask`; the concurrency fixture's call form stays). The name-shaped
  callee check also excludes `Vec4::new 1.0 2.0` (a literal head is a
  juxtaposed argument chain).
  Fixture: `pipes.nz` held three non-canonical lines by design; they are now
  canonical, and the comments describe the rule instead of the mapping.
  New test `format::tests::pipes_are_canonical`; the operators test's
  `xs|>map f` expectation became `map xs f` (D138 — a one-step pipe is a
  plain call). Suite 83/83. A throwaway `examples/probe*.rs` tree dump was
  used to find the shapes (deleted).
  Remaining machine rewrites, all still unowned: `let … in` → plain `let`
  and `in`s added/removed (D202/D206), closure → `function` and
  closure-that-only-applies-an-operator → `(+)` (D185), `Status::Pending`
  → `.Pending` wherever that resolves, `Option<User>` → `User?` (D140),
  `where` → angle brackets, labelled-arg reordering, `&` on a read-only
  argument, `Box::new` around a recursive payload (D278), `.into()` →
  `Target::from x`, annotation deletion / default move (need the `.nzi`
  declaration). Typed/skip: `.clone()` on `Rc` → `.share()` (D82),
  pipes done, `.iter()` done, `*%` done, `? .V` done, atom parens done,
  literal suffix done, `*score = 0` done. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.
  Next: task 15, session 12 — `let … in` ↔ plain `let` (D202/D206) or
  closure → `function` (D185); both look syntactic.

- Task 15, session 10 done: **parentheses around an atom are removed**
  (D210 — "parentheses around an atom" is non-canonical). New
  `atom_paren_removal` in `format.rs`, run right after `call_spacing`:
  a `Parens` whose single non-trivia content is an atom (the same
  predicate `call_spacing` uses — a `Path` starting with a name token,
  no StructLit, or a literal token) loses its brackets; `(42)`, `(a.b)`,
  `( pool.share() )` are rewritten. Keepers: a juxtaposed call inside
  the parens (`(foo x)`, `(Time::now ())` — content is Path + Arg = two
  non-trivia children), a non-atom (`(-1)`, `(w + 1)`), empty `()`
  (D298), `(0, 1)` (comma = two children) and **callee position** —
  `(self.on_click) event` (D210). A comment in either gap also keeps the
  parens (the deletion would eat it); both gaps must be whitespace-only.
  New test `format::tests::atom_parens_are_removed` (+ stability); suite
  82/82. No fixture changed — `(self.on_click) event` in `calls.nz` is
  kept by the guard, the doc-decisions `(await listener.accept(wait))`
  is an AwaitExpr (not an atom).
  **Guard-level gotcha (rule 6 lesson):** the first attempt checked the
  `Parens`' *parent* `Path` for a sibling `Arg`, but the tree wraps the
  parens in a `Path` whose own sibling carries the juxtaposed `Arg`
  (`File > Path > Parens`, then `Arg` beside the Path) — so the guard
  checks the siblings of the parent `Path` (and of the `Parens` itself).
  Verified with a throwaway `examples/probe.rs` tree dump (deleted).
  **Note for the next session:** the flagged favourite from session 9 —
  `String::from("Ada")` → `String::from "Ada"` — is already owned by
  task 12's `call_spacing` (verified: both touching and spaced spellings
  rewrite to the juxtaposed form); no work was needed for it.
  Remaining machine rewrites, all still unowned: nested calls → pipe /
  pipe over one nesting level → plain call (D138), `let … in` → plain
  `let` and `in`s added/removed (D202/D206), closure → `function` and
  closure-that-only-applies-an-operator → `(+)` (D185),
  `Status::Pending` → `.Pending` wherever that resolves,
  `Option<User>` → `User?` (D140), `where` → angle brackets, annotation
  deletion / default move (need the `.nzi` declaration), labelled-arg
  reordering, `&` on a read-only argument, `Box::new` around a recursive
  payload (D278), `.into()` → `Target::from x`. Typed/skip candidates:
  `.clone()` on `Rc` → `.share()` (D82), pipes done, `.iter()` removal,
  `*%` done, `? .V` done, atom parens done (this session). Standing
  note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 15, session 11 — nested calls → pipe (D138: `render
  (summarise (parse_rows text))` → `text |> parse_rows |> summarise |
  > render`) and the reverse (pipe over one level → plain call) are the
  largest remaining syntactic ones; `Status::Pending` → `.Pending` is
  next-simplest but "wherever that resolves" needs resolution.

- Task 15, session 9 done: **literal suffix → binding** (D44 — types go on
  the binding; `0_u32` doesn't exist canonically; the second
  `check --canonical` example in `toolchain.md`). Two changes:
  1. **lexer.rs**: a `_` followed by an ASCII letter is now a type suffix
    (`suffix_ahead`/`suffix` helpers in `lex_number`), kept inside the one
    Literal token (`0_u32`, `0.5_f64`, `0xff_u8`); `_`-then-digit stays a
    digit separator (`1_000`, `0b0000_1111`). Previously `0_u32` split into
    `0_u` + `32`. The tree keeps no structure for the suffix — the formatter
    re-derives it from the token text.
  2. **format.rs**: new `literal_suffix_removal` pass (runs after
    `deref_assign_removal`, before the spacing passes). It deletes every
    `_suffix` from a digit-leading Token, and when the literal is the value
    of a `let` with no TypeAnnot it inserts `: type` after the Pattern
    (`let mut count = 0_u32` → `let mut count: u32 = 0`). Guard details: the
    literal's parent must be a `Path` (the parser wraps every atom in Path —
    the grandparent is the LetStmt), and every other LetStmt child must be
    trivia/Pattern/`let`/`mut`/`=` (an `is_value` check — first version
    forgot the Path arm and always failed; debugged with eprintln, per rule
    6). With an existing annotation, or not a direct value (`log 0_u32`,
    `let x =\n  0_u32` block bodies), the suffix is only deleted (type
    comes from context/annotation, D44). New test
    `format::tests::literal_suffix_moves_to_the_binding` (doc example,
    separators untouched, float suffix, existing annotation, context, in a
    block); lexer test additions in `literals`. Suite 81/81.
  Remaining machine rewrites, all still unowned: nested calls → pipe / pipe
  over one nesting level → plain call (D138), `let … in` → plain `let` and
  `in`s added/removed (D202/D206), closure → `function` and closure-that-
  only-applies-an-operator → `(+)` (D185), parentheses around an atom,
  `String::from("x")` → `String::from "x"`, `Status::Pending` → `.Pending`,
  `Option<User>` → `User?` (D140), `where` → angle brackets, annotation
  deletion / default move (need the `.nzi` declaration), labelled-arg
  reordering, `&` on a read-only argument, `Box::new` around a recursive
  payload (D278), `.into()` → `Target::from x`. Typed/skip candidates:
  `.clone()` on `Rc` → `.share()` (D82), `unless` done, pipes done,
  `.iter()` removal, `*%` done, `? .V` done. Standing note:
  pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 15, session 10 — parentheses around an atom (e.g.
  `String::from("Ada")` → `String::from "Ada"`, D51/D212) is the simplest
  remaining rewrite: find a `Parens`-wrapped atom with a single non-trivia
  child and delete the brackets; check the D206/`log "hi"` precedent first.

- Task 15, session 8 done: **`*score = 0` → `score = 0` on a binding**
  (D276 — a name bound through `&mut` stands for the place itself). New
  `deref_assign_removal` in `format.rs`, run after `wrapping_op_removal`:
  an `AssignStmt`'s LHS is the sibling `Prefix` in front of it (`statement`
  parses the expression first, then opens the AssignStmt around operator
  and RHS), so the pass walks the tree with parents, finds each
  `AssignStmt`, and deletes the `*` token plus any space between it and a
  single-identifier operand. Covers `=` and every compound op (`+=` etc.),
  spaced spellings (`* score`), and blocks (indentation stays — the pass
  runs before layout). Guards: the operand `Path` must have exactly one
  non-trivia child, so `*self.score = 0` (Path > Token + Member) keeps its
  `*` (D276: explicit dereference of a reference value); a `*` prefixing an
  expression (`let y = *x`) is never touched. New test
  `format::tests::deref_assign_becomes_plain` (plain, compound, spaced,
  in a block, field stays, expression stays, raw-pointer rewrite);
  suite 80/80. **The binding check decision:** the machine rewrite says
  "on a binding", but the formatter cannot see types and a raw-pointer
  write cannot be told apart from a `&mut`-bound place syntactically (both
  are bindings; only the type differs), so every single-identifier
  `*x = …` is rewritten — DESIGN-Q left in `format.rs` and added under
  Open Questions. No doc or fixture writes through a raw pointer, so no
  fixture update was needed. Gotcha for the next session: editing
  `parser.rs` with python `rstrip`+append spliced the file in half — when
  a temp edit garbles a file, `git checkout -- <file>` restores it (the
  probe was temporary, so the restore was safe).
  Remaining machine rewrites from the Canonical Form list, all still
  unowned: literal suffix → binding (`0_u32` → `let count: u32 = 0`, the
  second toolchain.md output example), nested calls → pipe / pipe over one
  nesting level → plain call (D138), `let … in` → plain `let` and `in`s
  added/removed (D202/D206), closure → `function` and closure-that-only-
  applies-an-operator → `(+)` (D185), parentheses around an atom, `Status::
  Pending` → `.Pending` wherever that resolves, annotation deletion / default
  move (need the `.nzi` declaration), labelled-arg reordering, `Option<User>`
  → `User?` (D140), `where` → angle brackets, `&` on a read-only argument,
  `Box::new` around a recursive payload (D278). Typed/skip candidates:
  `.clone()` on `Rc` → `.share()` (D82), `.into()` → `Target::from x`,
  `unless` done, pipes done… Standing note: pre-existing dead-code warnings
  for `CALL`/`PREFIX`. Next: task 15, session 9 — the literal-suffix →
  binding rewrite is the flagged favourite (the second `check --canonical`
  output example in toolchain.md shows it).

- Task 15, session 7 done: **`.into_iter()` before `for` → `move place`**
  (D275/D80 — a place after `for … in` is borrowed; `move place` consumes
  it, and `.into_iter()` before `for` is non-canonical). New
  `into_iter_removal` in `format.rs`, run after `iter_mut_removal`:
  `for item in orders.into_iter()` → `for item in move orders`. The
  refactor: `iter_mut_removal`'s walk became the shared
  `member_call_removal(source, method, insert)` helper (the shape check is
  identical — a `Member` named `method` with an empty `()` Arg that is the
  last non-trivia child of a `Path` directly under a `ForStmt`); both
  `iter_mut_removal` (`"iter_mut", "&mut "`) and `into_iter_removal`
  (`"into_iter", "move "`) are thin wrappers over it. Same `for`-only
  restriction as `.iter_mut()`: a chain (`orders.into_iter().map(f)`) and
  a bare value keep their spelling — the machine list gives `.into_iter()`
  only the `for` case, no DESIGN-Q. New test
  `format::tests::into_iter_before_for_becomes_move_place` (rewrite, chain
  place, chain/value stays, stability); suite 79/79. No fixture held
  `.into_iter()`, so no fixture update was needed (unlike session 5's
  `.map_err` knock-on — check `grep -rn <spelling> crates/*/tests/` before
  assuming a fixture update). Remaining machine rewrites from the Canonical
  Form list, all still unowned: `*score = 0` → `score = 0` on a binding
  (D276 — the binding check session 6 flagged), literal suffix → binding
  (`0_u32` → `let count: u32 = 0`, the second toolchain.md output example),
  nested calls → pipe / pipe over one nesting level → plain call,
  `let … in` → plain `let` and `in`s added/removed (D202/D206 — the
  "body is an expression" test in toolchain.md is purely syntactic),
  closure → `function` and closure-that-only-applies-an-operator → `(+)`
  (D185 — both look syntactic), parentheses around an atom, and
  `Status::Pending` → `.Pending` wherever that resolves. Typed/skip
  candidates: `.clone()` on `Rc` → `.share()` (D82), `Box::new` around a
  recursive payload (D278), `.into()` → `Target::from x`, `Option<User>`
  → `User?`, `where` → angle brackets, `&` on a read-only argument,
  labelled-arg reordering, annotation deletion / default move (need the
  `.nzi` declaration). Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`. Next: task 15, session 8 — the syntactic ones above;
  `*score = 0` → `score = 0` is the flagged favourite.

- Task 15, session 6 done: **`hash.wrapping_mul(31)` → `hash *% 31`**
  (D180 — the `wrapping_add`/`wrapping_sub`/`wrapping_mul` methods are
  replaced by the `+%`/`-%`/`*%` operators, which are single lexer
  tokens). `wrapping_op_removal` in `format.rs`, run after
  `labelled_question_removal`: a `Member` named `wrapping_*` whose call
  has exactly one argument gets `.name(` and `)` removed and the operator
  inserted between object and argument. Two argument shapes, both
  handled: the paren form (an `Arg` inside the `Member`, argument in a
  nested `Arg` child) and the juxtaposed form (D206 — the `Arg` is a
  *sibling* of the `Path`, not of the `Member`; the first attempt looked
  for it under the `Member`'s parent and found nothing). Soup stays: no
  argument, a top-level comma, or two sibling `Arg`s. The result
  re-parses as a `BinOp`, so `operator_spacing` canonicalises the
  operator's spacing. New test
  `format::tests::wrapping_methods_become_operators` (all three
  operators, juxtaposed form, chained members, call argument, soup,
  stability); suite 78/78. Gotcha for the next session: `call_spacing`
  runs *before* the rewrite passes, so a call argument inside a rewrite
  is already canonicalised (`fib(n)` → `fib n`) — test expectations must
  use the canonical spelling. Remaining candidates from the Canonical
  Form list: `*score = 0` → `score = 0` (D276 — needs a binding check:
  a `*` on a raw pointer or reference-value dereference stays, and the
  formatter can't see types, so decide how to tell `&mut`-bound places
  from pointer derefs syntactically), `.into_iter()` before `for` →
  `move place` (D275/D80), `.clone()` on `Rc` → `.share()` (D82 — also
  type-dependent), nested calls → pipe, labelled arguments out of
  declaration order, `Box::new` around a recursive enum's payload.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 15, session 5 done: **`.map_err(E::V)?` / `.ok_or(E::V)?` →
  `? .V`** (D259/D62 — the labelled `?` replaces the combinator spellings,
  on Result and on Option). `labelled_question_removal` in `format.rs`,
  run after `match_borrow_removal`: a `Member` named `map_err`/`ok_or`
  whose `Arg` is exactly `( path )`, where the inner is one `Path` of
  `ident (:: ident)+` (at least one `::` — a bare ident is a value, not a
  variant constructor), and the next non-whitespace char after the `)` is
  `?`, gets the whole `.map_err(…)?` span replaced by ` ? .<last segment>`.
  Idempotent (the result holds no `map_err`/`ok_or` member). New test
  `format::tests::map_err_and_ok_or_become_labelled_question` (rewrite,
  stability, bare-ident stays, no-`?` stays); suite 77/77. Knock-on:
  `doc-decisions.nz` held the doc's non-canonical
  `.map_err(EchoError::Io)?` lines — fixtures format to themselves, so
  the three lines became the canonical `? .Io` spelling. Gotcha for the
  next session: the fixture test failed loudly on this — any rewrite whose
  non-canonical spelling appears in a doc block needs the fixture updated
  in the same session. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 15, session 6 — remaining candidates from the Canonical Form
  list: `*score = 0` → `score = 0` on a binding (D276 — note: a `*` on a
  raw pointer or an explicit dereference stays, so the rewrite needs the
  binding check), `hash.wrapping_mul(31)` → `hash *% 31` (D180),
  `.into_iter()` before `for` → `move place` (D275; the `iter_mut_removal`
  shape with `move ` instead of `&mut `), `.clone()` on `Rc` → `.share()`,
  nested calls → pipe (D-something in the list; check the doc).

- Task 15, session 4 done: **`match &x` → `match x`** (D275/D78 — a place
  after `match` is borrowed, so the shared borrow is redundant; `&mut` and
  `move` are the canonical spellings and stay). `match_borrow_removal` in
  `format.rs`, run after `unless_removal`: a `MatchExpr` whose first
  non-trivia child after the `match` token is a `Prefix` whose operator
  token is `&` not followed by `mut` loses the `&` and the same-line gap
  between it and the operand (`match x`, never `match  x`). Nested `&&x`
  loses its outer `&` this pass and its inner one next round — idempotent.
  New test `format::tests::match_borrow_is_removed` (plain `&` removed,
  `&mut` kept, non-borrow prefix kept); suite 76/76. Gotcha for later
  passes: a `Prefix` node's children can start with `Trivia(Whitespace)`
  before its operator token, so find the operator's position first and
  skip past *that* index — `skip(1)` lands on the operator itself.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 15, session 5 — remaining easy candidates: `*score = 0` →
  `score = 0` (check D278's text first — it says payloads are matched as
  `&Expr`, so confirm which construct the rewrite targets),
  `hash.wrapping_mul(31)` → `hash *% 31` (D264-adjacent), `.map_err(E::V)?`
  / `.ok_or(E::V)?` → `? .V` (D259, same Question machinery as task 8's
  `?`-label work), `.into_iter()` before `for` → `move place` (session 3's
  note: the machine list omits it but D275 implies `move`, not removal).

- Task 15, session 3 done: **`.iter_mut()` before `for` → `&mut place`**
  (D275). `iter_mut_removal` in `format.rs`, run after `iter_removal`: a
  `Member` named `iter_mut` with an empty `Arg` that is the last non-trivia
  child of a `Path` directly under a `ForStmt` gets the `.iter_mut()`
  removed and `&mut ` inserted touching the place's first token (`for item
  in cart.items.iter_mut()` → `for item in &mut cart.items`). Only the
  `for` case rewrites — the docs' machine list gives `.iter()` the chain
  case (D264) but `.iter_mut()` only the `for` case, so `xs.iter_mut()
  .map(f)` and a bare `xs.iter_mut()` keep their spelling (no DESIGN-Q).
  Added a `parent_of_node(tree, id)` helper (fresh walk) for the shape
  check. New test `format::tests::iter_mut_before_for_becomes_mut_place`
  (for collection, chained place, chain/value stays, stability); suite
  75/75. Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Note for later sessions: **`.into_iter()` before `for`** is still
  unowned, and session 2's note called it "the removal" — but D275 says a
  call result is consumed and `move place` consumes, so `.into_iter()`
  should become `move place`, not a plain removal (the docs' machine list
  omits it; the comment in `format.rs` records this).
  Next: task 15, session 4 — easiest remaining candidates: `match &x` →
  `match x` (D275, same Member/shape machinery) or `*score = 0` →
  `score = 0` (D278 — check the D-number in decisions.md first).

- Task 15, session 2 done: **`unless c` → `if !c`** (D38 — note: the
  TODO previously cited D256 for this, but D256 is "Borrows at a call";
  the removal of `unless` is D38, "`unless` is removed; `if !` is the one
  way to negate"). `unless_removal` in `format.rs`, run after
  `iter_removal`: a token-range rewrite of every Ident token whose text is
  `unless` to `if !`, skipping a `.unless` member access (a field named
  `unless`); the same-line whitespace gap between `unless` and its condition
  is consumed by the edit, so the result is `if !open`, never `if ! open`
  (no later pass touches a prefix `!`'s spacing — prefix ops keep what the
  author wrote). `unless` is not a keyword, so no parser/layout change.
  New test `format::tests::unless_becomes_if_not` (inline form incl.
  stability, one-line negated statement, `.unless` member kept); suite
  74/74. Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Remaining Canonical Form rewrites (pick one per session): `.iter_mut()`
  before `for` → `&mut place` and `.into_iter()` removal (D80/D275 — same
  Member machinery as the `.iter()` removal); `match &x` → `match x`
  (D275); `*score = 0` → `score = 0` (D278?); `hash.wrapping_mul(31)` →
  `hash *% 31` (D264-adjacent, check D-number); `.map_err(E::V)?` /
  `.ok_or(E::V)?` → `? .V` (D259); nested calls → pipes and the reverse
  (D275-ish; a *literal suffix → binding* rewrite like `0_u32` → `: u32`
  on the binding). Typed rewrites the layout formatter cannot answer yet —
  consider skipping with a reason once reached: `.into()` → `Target::from
  x`, `Box::new` around a recursive payload, `.clone()` on `Rc` →
  `.share()`, `Status::Pending` → `.Pending`, labelled args reordering
  (needs the declaration from the `.nzi`), annotation deletion / default
  move on `val` lines, `let … in` → plain `let`, `in`s added/removed
  (D202/D206), `where` → angle brackets, `&` on a read-only argument,
  closure → `function` / `(+)` (D185), parentheses around atoms (also
  `Option<User>` → `User?` — needs the type question).
  Next: task 15, session 3 — `.iter_mut()`/`.into_iter()` removal is the
  easiest (same Member-walk shape as `iter_removal`); grep D80/D275 first.

- Task 15, session 1 done: **`.iter()` removal** (D264, D80/D275) —
  `iter_removal` in `format.rs`, run after `call_spacing`. A `Member`
  named `iter` with an empty `Arg` loses its `.iter()` when the next
  token after `()` is `.` (chain continues with an iterator method,
  D264) or when the member is the last element of a `Path` that is a
  direct child of a `ForStmt` (the `for` collection, D80/D275). A bare
  `xs.iter()` as a value keeps its spelling (docs only spell the two
  removals — no DESIGN-Q needed). New test
  `format::tests::iter_calls_are_removed` (chains across lines included,
  stability checked); suite 73/73. Standing note: pre-existing dead-code
  warnings for `CALL`/`PREFIX`.
  Remaining Canonical Form rewrites for future task-15 sessions (pick
  one per session): `unless c` → `if !c` (D256); `.iter_mut()` before
  `for` → `&mut place` and `.into_iter()` removal (D80/D275 — same
  Member machinery as this session); `match &x` → `match x` (D275);
  `*score = 0` → `score = 0` (D278?); `hash.wrapping_mul(31)` →
  `hash *% 31` (D264-adjacent, check D-number); `.map_err(E::V)?` /
  `.ok_or(E::V)?` → `? .V` (D259); nested calls → pipes and the reverse
  (D275-ish; a *literal suffix → binding* rewrite like `0_u32` →
  `: u32` on the binding). Typed rewrites the layout formatter cannot
  answer yet — consider skipping with a reason once reached: `.into()`
  → `Target::from x`, `Box::new` around a recursive payload, `.clone()`
  on `Rc` → `.share()`, `Status::Pending` → `.Pending`, labelled args
  reordering (needs the declaration from the `.nzi`), annotation
  deletion / default move on `val` lines, `let … in` → plain `let`,
  `in`s added/removed (D202/D206), `where` → angle brackets, `&` on a
  read-only argument, closure → `function` / `(+)` (D185), parentheses
  around atoms (call_spacing already covers spaced call arguments).
  Next: task 15, session 2 — `unless c` → `if !c` is the easiest pure
  spelling rewrite; grep decisions.md for D256 first.

- Task 14 done: `nozomi fmt <file.nz>` — `main.rs` now dispatches `check`/`fmt`
  (a bare `<file.nz>` still means check); `fmt` reads the file, calls
  `nozomi_syntax::format::format` and writes it back in place, exiting 0
  whatever the parse said (the formatter formats broken code too). Tests in
  `crates/nozomi/tests/fmt.rs`: `fmt_rewrites_a_badly_formatted_file`,
  `fmt_is_stable` and `fmt_formats_broken_code_too`; fixture
  `tests/fixtures/fmt-bad.nz` holds the bad content (tests copy it to a
  unique temp-dir path so parallel runs don't race — the workspace shares
  the repo-root `target/`, so a crate-local `target/` is untracked). Suite
  72/72. Notes for later sessions: `format()` preserves the source's
  trailing-newline state (a file without a final newline gets no output
  newline); and `compute( 1,2 )` currently formats to `compute  1 2 ` —
  the juxtaposed rewrite (D169) leaves the inner spaces of the original
  argument list, which looks untidy; if canonical form wants single
  spacing there, that is a `call_spacing` refinement (candidate for task
  15). Next: task 15 — machine rewrites the formatter doesn't own yet.

- Task 12, session 12 done (statement-`if` lines + blank lines; task 12
  checked off): two new pass-0 paths in `format.rs`.
  1. **Statement-`if` line breaking (D263/D307).** A statement-level `if`
     (an `IfStmt` whose parent is a `Block` or the `File`) with no `else`:
     the `if … then` header and a single-statement body join onto one line
     when the joined line fits in 80 columns, and a one-line `if` wider
     than 80 columns breaks after its `then` (the body line's width comes
     from the indentation pass — the deeper line after a `then` header
     opens a block, D204). The join works on the body's **token span**, not
     on counting Block children: a juxtaposed call is a `Path` plus a
     sibling `Arg` (D206), so one statement can be several nodes (first
     attempt counted children and missed `log "tick"`). A multi-line body,
     an `if` with `else`, a non-whitespace gap (comments) or a trailing
     comment keeps its lines. DESIGN-Q left: whether a trailing comment
     counts toward the 80 columns (the pass counts it — the joined *line*
     must fit — simplest reading). Fixture effect: `matching.nz`'s
     `if let .Shipped at = order.status then` / `notify order.id at` joins
     (D307 makes the split spelling non-canonical there), so that fixture
     was updated — the one fixture the new pass changes.
  2. **Blank lines.** The docs hand blank lines to the formatter but spell
     no canonical rule, so the simplest one is taken: a run of consecutive
     empty lines collapses to one (DESIGN-Q left). Fixture effect:
     `doc-principles.nz` ended with a blank line at EOF, which the pass
     removes — updated. `apply_edits`/`dedupe_by_range` are now generic
     over the replacement type (the break edit is a `String`, not
     `&'static str`).
  New tests: `single_statement_ifs_are_one_line_when_they_fit`,
  `wide_statement_ifs_break_after_then`, `blank_line_runs_collapse_to_one`
  (each checks stability). Suite 69/69. Task 12 is done: the formatter
  owns indentation, every spacing construct the fixtures use, statement-
  `if` lines and blank lines; general 80-column line breaking (method
  chains) has no doc rule and the fixtures' over-80 lines format to
  themselves, so nothing is left for it. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.
  Next: task 13 — speed: `crates/nozomi_syntax/examples/bench.rs`, repeat
  the fixtures to ~1 million lines, `timeout 120 cargo run --release
  --example bench`, record lines/sec.

- Task 12, session 11 done (`then` + type-arrow spacing): two
  increments, both trivial because the shapes were already right.
  1. `keyword_spacing` now also takes `Keyword::Then`: one space on both
    sides (`if c then …`, D204 — `then` is one of the block-opening
    words), same line-only constraints as `in`/`else` (a `then` at end of
    line keeps its break). `then` is a direct token child of `IfStmt`
    (verified via `dump_trees`), but the pass is token-level anyway —
    `then` never has another role.
  2. **Type arrows.** Every `->` in a type (a `val` line,
    `let subtotal … :Money->usize`, a binding annotation `let v: u32 ->
    u32 = f`) is a direct token child of the `TypeArrow` node
    (`parser.rs::type_inner`'s arrow chain opens `TypeArrow` before
    taking `->`), so `arm_spacing`'s tree walk now also matches
    `NodeKind::TypeArrow` and gives its `->` one space on both sides —
    the same spelling an arm's `->` already had. No new pass needed.
  Verified via `dump_trees` (the `let f a = if a then …` / `val cost …`
  sources added there permanently — shape confirmed: `TypeArrow >
  Token(->)`, `IfStmt > Token(then)`). All 28 fixtures still format to
  themselves (they already spell ` -> ` and ` then ` correctly, so the
  new passes change nothing on them). New test:
  `then_keywords_and_type_arrows_get_canonical_spacing` (including the
  end-of-line `->` opener keeping its break). Suite 66/66. Standing note:
  pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 12, session 12 — blank lines (no canonical rule in the docs;
  DESIGN-Q candidate) and/or 80-column breaking (fixtures have lines over
  80 columns, so the rule needs a fixture-free test); the formatter
  otherwise owns every spacing construct the fixtures use.

- Task 12, session 10 done (path/dot + `in`/`else` spacing): two new
  token-level passes in `format.rs`. 1. `dot_colon_spacing`: `::`
  touches on both sides (`sqlite::sqlite3`, turbofish `::<T>`); a dot
  touches what follows (`items.len`, `? .ReadSource`, `...`, `..`);
  before a *lower-case* ident a dot is a continued chain (D210: "a dot
  after a space is a variant before an upper-case letter and a continued
  chain before a lower-case one"), so its left side touches too
  (`items . len` → `items.len`); before an *upper-case* name (a variant)
  the author's left-side spelling is kept — `status: .Pending`,
  `key_down(.Right)` and `| .Pending` all differ in fixtures, so the
  space is meaning, not style. Two guard lessons: (a) `next_is_lower_ident`
  must check the token's first *character*, not just `TokenKind::Ident`
  (every Ident is an Ident — the first run joined `.Pending` too and broke
  four tests); (b) a `}` after a dot is owned by `brace_spacing` (one
  space before `}`: `fun { x, .. } -> x`), so the dot pass skips that gap.
  2. `keyword_spacing`: `Keyword::In` and `Keyword::Else` get one space on
  both sides (`for … in`, `let … in` openers, `if … else`), same line-only
  constraints (an `in`/`else` at end of line keeps its D204 break).
  Both tests (`paths_and_dots_get_canonical_spacing`,
  `in_and_else_keywords_get_one_space`) passed after the two guards; all
  28 fixtures still format to themselves. Suite 65/65. Standing note:
  pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 9 done (brace spacing + closure `->`): two increments.
  1. New pass `brace_spacing` (pass 0, after `equals_spacing`): braces mean
     only named fields (D198 — blocks are indented, `#{…}` is one lexer
     token), and every named-field group gets exactly one space before a
     `{` (when not at line start), after a `{` and before a `}` — struct
     literals, record updates, record patterns, field views (`&mut self { log }`)
     and closure pattern parameters (`fun { x, .. }`). Token-level like
     `comma_spacing`, same line-only constraints; a gap holding a comment
     keeps its bytes automatically (the comment is trivia, so the gap to
     the next real token crosses the newline). Two guards where another
     pass owns the gap: a `}` before a comma (comma_spacing: no space)
     and a `}` before a closer `)`/`]` (nested closers group and touch —
     `Ok (Db { handle })` in doc-interop.nz). Empty braces get one space
     (`Foo{}` → `Foo { }`) — no doc example spells them, simplest choice.
  2. `arm_spacing` now also walks `Closure` nodes: a `fun` closure's `->`
     is a direct token child of `Closure` (`parser.rs::closure`'s
     `expect_punct`), so `fun{ x, .. }->x` gets the arm's `->` spelling.
     (`function` keyword closures' arms are `Arm`s already.) New test:
     `braces_get_canonical_spacing`. Suite 63/63. Standing note:
     pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 8 done (or-pattern `|` and `=` spacing): two small
  increments. 1. `arm_spacing`'s tree walk now also matches `OrPattern`
  nodes: the `|` inside a tuple pattern (`(.Hr | .Si | .At, [only])`, D182)
  is a direct token child of the OrPattern and gets one space on both sides,
  the same spelling as an arm's `|`. Note the parser quirk found while
  testing: a top-level `| .A | .B` (no brackets) is *two* `Arm`s —
  `pattern`'s OrPattern branch requires `depth > 0` — so it was already
  owned by the arm-head pass. 2. New pass `equals_spacing` (runs after
  `colon_spacing`): every `=` whose parent names its role — `LetStmt`
  (binding value, D44), `Def` (definition body), `ConstItem`, `TypeAlias`
  and `LabeledParam` (`~port:u16 = 5432`, D216; `~(workers = 4)`) — gets
  exactly one space on both sides. `AssignStmt`'s `=` stays with
  `operator_spacing`; `==` is its own token. Same line-only constraints:
  an `=` at end of line (D204 opener) keeps its break. Two new tests:
  `or_pattern_pipes_get_canonical_spacing`, `equals_signs_get_canonical_spacing`
  — both passed first run. Suite 62/62. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 7 done (colon spacing): `format.rs` gained
  `colon_spacing` (pass 0, after `comma_spacing`). The canonical spelling
  depends on the colon's role, which the tree names by the colon's parent
  (the colon is a direct token child of its owning node): ValLine and Def
  colons get one space on both sides (D199 `val name : type`, D212 `let
  subtotal (items: &[Item]) : Money =`); a label's colon touches on both
  sides (D158/D199/D216 `~port:u16`, `~port:6543`); every other colon —
  binding annotation (D44 `let n: u32`), struct/literal fields, parameter
  annotations, `const`, `<T: Bound>` — gets no space before and one space
  after. A label is recognised by spelling too (`~ ident` before the
  colon), because a definition's `(host, ~port:u16)` group is one flat
  `Params` node with no `LabeledParam` parent. Same line-only constraints
  as the other spacing passes. New test: `colons_get_canonical_spacing`;
  `commas_get_canonical_spacing` updated (field values are owned now).
  **Parser fix (latent bug):** `paren_group` only decremented its bracket
  level on the *matching* closer, so the `]` of `&[Item]` in
  `(items: &[Item]) : Money` left the group open and `Params` swallowed the
  whole rest of the line (annotation and body inside Params — lossless but
  structurally wrong). It now decrements on any closer; the group closes at
  level 0. Verified: the annotation colon is a `Def` child again, so the
  D212 spacing rule applies. Suite 60/60. Deliberate choices: the space
  after `{` in `Point {x: 0}` is not owned (test spells it canonically);
  `::` is its own token and untouched. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 6 done (comma spacing): `format.rs` gained
  `comma_spacing` (pass 0, last of the spacing passes — after
  `call_spacing`, so the commas a juxtaposed rewrite removes are already
  gone; the pass owns the *remaining* commas: method calls, struct-literal
  fields, tuples, def parameter lists, turbofish generic lists). A comma
  token gets no space before it and exactly one space after it (D145: "
  methods keep parentheses and commas"; every fixture writes `, `, so
  that's canonical). The pass works on the lexed tokens alone — commas are
  self-describing, no tree needed — with the same line-only constraints as
  operator spacing: a gap is rewritten only when both neighbours are on the
  same line and the gap holds only spaces/tabs, so a comma at end of a
  line keeps its break and a trailing comment keeps its alignment.
  New test: `commas_get_canonical_spacing` (method calls, struct fields,
  tuples, params, turbofish; plus end-of-line comma and trailing-comment
  cases). Suite 59/59. Deliberate choices: field-value colon spacing
  (`x:0`) stays as written — the test documents it — because colon spacing
  is not owned yet; `f(a, b)` is a `call_spacing` rewrite to `f a b`, not
  a spacing fix, so the test uses a method call to show comma spacing with
  a trailing comment. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.

- Task 12, session 5 done (match-arm head spacing): `format.rs` gained
  `arm_spacing` (pass 0, after `call_spacing` and `operator_spacing`). An
  `Arm` node's structural tokens — the opening `|`, the `when` keyword, the
  `<-` halves of a `select` channel (two tokens `<` and `-`, D291) and the
  `->` before the body — are direct token children of the Arm (verified in
  `parser.rs::arm`), so the pass walks `Arm` nodes and fixes the whitespace
  gaps around each: one space on both sides of `|`/`when`/`->`/`-`, one
  space before `<` and between `<` and `-` so `<-` touches. Same-line and
  space-only constraints as operator spacing, so an `->` at end of line
  keeps its break and a comment gap keeps its bytes. A boundary between two
  arm tokens is claimed by both neighbours, so edits are deduped by range
  before `apply_edits` (a duplicate would double the space). Not owned:
  the or-pattern `|` inside a `Pattern` node (pattern tokens are not direct
  Arm children), commas in method calls, ValLine `->`s. New test:
  `match_arm_heads_get_canonical_spacing`. Suite 58/58. Why arm spacing and
  not the status-line candidates: blank lines have no canonical rule in the
  docs (a DESIGN-Q would be needed), and 80-column breaking is undercut by
  four fixture lines over 80 columns that format to themselves (the docs'
  own `val ship_all` and `par_iter` lines).
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 4 done (call spacing): `format.rs` gained
  `call_spacing` (pass 0, runs before operator spacing) plus a shared
  `apply_edits` helper. Two tree shapes carry the call spellings:
  1. **Touching argument lists** (`Arg` whose first token child is `(`
     touching the token before it). The parser opens that `Arg` inside the
     callee's `Path` (free function) or inside a `Member` (method), so the
     parent's kind decides: a method keeps its parentheses and commas
     (D298); a free function is rewritten juxtaposed — `log("hi")` →
     `log "hi"`, `f(a, b)` → `f a b` (a comma with a space or line break
     beside it just goes away; a touching one becomes the separating
     space), and a zero-argument call becomes `name ()` — but only when the
     callee ends in a name, so a turbofish keeps its touching `()`
     (`query::<(&mut Transform, &Velocity)>()`, doc-ponko fixture).
  2. **Spaced argument parentheses** (`Parens` inside a `Path` inside an
     `Arg`). When the content is a single atom, the parentheses are removed
     if the callee is a free function (`serve (pool.share())` →
     `serve pool.share()`) or joined to the callee if it contains a `Member`
     (`carrier.track (order.id)` → `carrier.track(order.id)`, D169's error
     case). An atom is a `Path` whose first non-trivia child is a Token
     *and* which carries no `StructLit` — a `Path` wrapping a `Closure`,
     `IfStmt`, `MatchExpr` or `StructLit` is not an atom, so `(fun tasks ->
     …)`, `(Db { handle })` and `(Time::now ())` (Path + Arg siblings) keep
     their parentheses; `(-1)` and `(w + 1)` (Prefix/BinOp) keep theirs;
     empty `()` keeps (D298). A parenthesised *callee* (`(self.on_click)
     event`, `(env::get …).expect(…)`) is never touched: its `Parens` is
     not inside an `Arg`. New tests: `call_spacing_is_canonical`,
     `parens_that_carry_meaning_are_kept`. Suite 57/57 — note the session
     commit message says 58/58 because the run that counted 58 included a
     throwaway dump test; the real count is 57.
  Fixture edits (the docs show non-canonical spellings; fixtures must format
  to themselves): `calls.nz` last two lines are now canonical (`log "hi"`,
  `serve pool.share()`) with updated comments, and `operators-and-equality.nz`
  `has_stock()` → `has_stock ()` (D210: a `(` touching a free function's
  name is non-canonical; the doc's own example is non-canonical).
  Deliberate choices: a spaced `.name (atom)` always joins — whether the
  `.name` is a method or a field is a type question the formatter cannot
  answer (the docs only ever spell a field access with a nested call after
  it); `carrier.track (order.id)` is the doc's error example and joining is
  its help. Rustc quirk found while debugging: a multi-line
  `let Some(..) = f(|x| { … }) else { continue; }` needs the `;` after the
  else block's `}` (the codebase already writes `};` in `operator_spacing`).
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 12, session 3 done (operator spacing): `format.rs` gained
  `operator_spacing` (pass 0, runs before the indentation pass): it parses
  the source, finds every `BinOp`/`AssignStmt` node, takes its operator
  token, and rewrites the whitespace gaps around it to exactly one space
  (D210). New tests: `operators_get_one_space_on_both_sides`,
  `prefix_operators_keep_their_spacing`,
  `operators_at_end_of_line_keep_the_break`. Suite 55/55.
  Key tree fact found via `dump_trees`: a `BinOp`/`AssignStmt` node's
  **first child is not always the operator** — the whitespace trivia before
  the operator is flushed *into* the node ahead of the token (the parser
  opens the node after the LHS, and `take()` attaches the leading trivia to
  the innermost open node). The operator is the first child whose kind is
  `Token`. Later sessions that read node children should expect trivia
  leaves inside structural nodes too.
  Deliberate choices (see also the open question below): the touching
  spelling `a+b` is normalised to `a + b` because every fixture writes both
  sides; a gap that crosses a line or holds a comment is left alone, so an
  operator at end of line keeps its break and trailing-comment alignment
  survives. `=` in `let`/`val`/`def` (LetStmt/ValLine/DefBody), commas and
  D169 call/index spacing are not owned yet — later sessions.

- Task 12, session 2 done (indentation): `format.rs` now runs lexer +
  layout, tracks open-block depth per physical line, and rewrites the
  leading indentation of *boundary* lines (a line whose first token is
  preceded by a NEWLINE) to `depth × 2` spaces (D198: two spaces; D204:
  nesting is grammar, the formatter owns line breaks). Continuation lines
  (`.method` chains, lines inside brackets), comment-only lines and empty
  lines keep their bytes. New tests: `four_space_indents_become_two_spaces_per_level`,
  `tabs_become_two_spaces_per_level`, `continuation_lines_keep_their_indent`,
  `indented_first_line_is_reindented` (each also checks canonical output
  formats to itself). Suite 52/52.
  Byproducts found while fixing fixtures:
  - `layout.rs`: `select` (an ident, not a keyword) and a line ending with
    `function` now open blocks (their arms/body indent below them);
    `opens_block`/`is_header` became `&self` methods so they can compare
    token text. Module doc updated.
  - `parser.rs`: the `function` arm loop skips NEWLINE+INDENT and consumes
    the block's DEDENT (else the outer `statements()` eats the DEDENT and
    breaks, losing the rest of the file); `run()`'s leftover loop now also
    passes over layout noise (NL/IND/DED) so every leftover token is kept —
    that is what makes mutation soups lossless when a DEDENT orphans them.
  - `modules-and-interfaces.nz`: `impl Order` body reindented to 2 spaces
    (byproduct of the above).
  Next: another construct for the formatter — spacing around operators is
  the obvious candidate; check D-numbers in "## `nozomi fmt"" first.

- Task 12, session 1 done (skeleton): `crates/nozomi_syntax/src/format.rs`
  with `pub fn format(source: &str) -> String` returning the input
  unchanged, wired into `lib.rs`; test `format::fixtures_format_to_themselves`
  asserts `format(fixture) == fixture` for every `.nz` file in
  `crates/nozomi_syntax/tests/fixtures/` (it reads the same directory as the
  `fixtures.rs` integration test; filter with `scripts/test.sh format::`).
  Doc comments in `format.rs` summarise what the formatter owns, from
  "## `nozomi fmt`" and "## Canonical Form" in `toolchain.md` plus D67, D198,
  D204, D210, D298 — later sessions implement against those. Suite is now
  48/48. No CLI `nozomi fmt` command yet; task 12 doesn't ask for one (task
  11's `check` does). Next session: pick one construct to really format —
  indentation (two spaces, D198/D204) is the first candidate — plus a test
  with badly formatted input for that construct.

- Task 11 done: `crates/nozomi/src/main.rs` — `nozomi check <file.nz>` (a bare
  `<file.nz>` also works). Parses via `nozomi_syntax::parse`, sorts errors by
  range start, prints each as `file:line:column: error: message` (line and
  column are 1-based, column counted in characters, not bytes), exit 1 on
  errors, 0 otherwise. No symbolic codes/suggestions yet — the parser only
  has a range and a message (`tree::ParseError`), so "## Diagnostics" in
  `toolchain.md` is followed as far as a parser alone can. Tests:
  `crates/nozomi/tests/check.rs` (4 tests) runs the binary via
  `CARGO_BIN_EXE_nozomi` against `crates/nozomi/tests/fixtures/check-good.nz`
  and `check-broken.nz`; those `.nz` files do NOT hit the nozomi_syntax
  fixtures test (that reads only its own `tests/fixtures/`). **Important for
  later sessions:** `scripts/test.sh` now runs `cargo test --workspace` (it
  used `-p nozomi_syntax` only), so `nozomi` crate tests are covered; the suite
  is 47/47. Note: nozomi_syntax's `dump_trees` test is where past sessions
  verify tree shape; the CLI has no tree here, only diagnostics.
  Next: task 12 — `crates/nozomi_syntax/src/format.rs`, skeleton returning
  input unchanged; read "## `nozomi fmt`" and "## Canonical Form" in
  `../docs/design/toolchain.md` plus D67, D198, D204 first.

- Task 10 done: `crates/nozomi_syntax/tests/mutations.rs` — xorshift64 with a
  fixed seed (`SEED`, mixed with the fixture-name length per file) makes
  2,000 broken versions of every fixture (delete, duplicate, swap of random
  byte ranges chosen at char boundaries, or insert of a random character
  from `()[]{}<>|=-:.'"#\n `); `parse` must not panic (caught via
  `catch_unwind`) and `tree.to_text()` must equal the broken input. The
  first failure prints its seed, fixture, version and input. **The test
  passed on the first run of the parse** — 58,000 mutations, zero panics,
  zero lost bytes; the only bug was in the test itself: `boundaries` used
  `i + 1`, which split multi-byte characters (the `…` in doc-decisions.nz);
  it now uses `i + ch.len_utf8()`. So the task-2 progress guards plus the
  lossless tree already cover broken input. Suite is 43/43. Note for task
  11: `scripts/test.sh mutations::` matches nothing (the integration test
  is `mutations_never_panic_or_lose_text`); it takes ~9 s, so the full
  suite now runs ~10 s.
  Next: task 11 — `nozomi check <file.nz>` in `crates/nozomi`; read
  "## Diagnostics" in `toolchain.md` first.

- [x] **1. The tree is its own child (`tree.rs`, `Builder::finish`).**
  The parser closes the root node itself, and `close()` then pushes the
  root's id onto `self.buffer`. `finish()` takes the `else if
  !self.buffer.is_empty()` branch and makes the *whole buffer*, root id
  included, the root's children. That overwrites the root's real children
  and makes the root its own child, so `to_text()` walks root → root → …
  forever while its stack grows. Fix: in that branch, drop the root's own id
  from the buffer and *append* the remaining trivia leaves to the root's
  existing children (they are the last entries in `self.children`, so the
  range stays contiguous). Done when `scripts/test.sh tree::` passes.
- [x] **2. Find every parser and lib test that still hangs, crashes or
  eats memory.** Run `scripts/test.sh` and fix each one. A parse function
  that recurses or loops on bad input must always consume at least one
  token first. `parser::tests::broken_input_is_kept_not_dropped` overflowed
  the stack before task 1 was fixed; check it again. Done when
  `scripts/test.sh` finishes with no TIMED OUT, KILLED or STACK OVERFLOW
  (tests may still fail).
- [x] **3. Lexer: 3 failing tests.** `literals` (char literal after `'`),
  `spacing_and_touching`, `comments_are_trivia`. Edit only `lexer.rs`.
  Done when `scripts/test.sh lexer::` passes.
- [x] **4. Layout: 9 failing tests.** Most show `NL` and `DED` (dedent)
  tokens in the wrong order, also at the end of the file, so look for one
  shared cause first. The rule is in `../docs/design/syntax-sketch.md`,
  "### The Layout Rule" (decision D204). Done when
  `scripts/test.sh layout::` passes.
- [x] **5. Parser: the remaining failures,** one test per session. List
  them with `scripts/test.sh parser::`.
- [x] **6. End to end: `tests::word_counter` in `lib.rs`.**
- [x] **7. Set up doc fixtures.** Create `crates/nozomi_syntax/tests/fixtures.rs`:
  a test that parses every `.nz` file in `crates/nozomi_syntax/tests/fixtures/`
  and checks, for each file, that there are no parse errors and that
  `tree.to_text()` equals the file. It must name the failing file. Add one
  fixture: the "## The Shortest Real Program" example from
  `../docs/design/syntax-sketch.md`.
- [x] **7b. Layout: always NEWLINE before DEDENT (decided by the owner,
  2026-12-12).** Every logical line ends with NEWLINE, then any DEDENTs,
  as in Python's tokenizer, also when only an inner block closes. In
  `layout.rs::reindent`, emit NEWLINE unconditionally and remove the
  `DESIGN-Q` comments; update the expected events in
  `else_lines_up_with_if` and `nested_blocks` (cite this TODO entry, not a
  D-number); then simplify the parser's DEDENT handling (`block`,
  `statements`) so it expects exactly this one shape. Done when
  `scripts/test.sh` passes and `grep -n DESIGN-Q crates` finds nothing in
  `layout.rs`.
- [x] **8. Doc examples become fixtures, one section of
  `../docs/design/syntax-sketch.md` per session.** Copy the section's Nozomi
  code blocks (```` ```text ````) into
  `tests/fixtures/<section-name>.nz`. Skip blocks that are not Nozomi (shell
  commands, compiler output) and lines marked `// error`, which show
  mistakes on purpose. Then fix the lexer, layout or parser until the
  fixture passes. When a section is done, add it to the list below and
  leave this task unchecked. Check it off only when every section is done.
  Sections done: The Shortest Real Program (fixture
  `tests/fixtures/the-shortest-real-program.nz`, both `text` blocks, the
  console block skipped); A First Look (fixture
  `tests/fixtures/a-first-look.nz`, both `text` blocks — the `.nzi`
  interface and the `.nz` bodies concatenated into one file); Data (fixture
  `tests/fixtures/data.nz`, all five `text` blocks; the `// error[use-after-move]`
  line in the record-update block skipped, the other `//` comments kept as
  trivia); Variables and Literals (fixture
  `tests/fixtures/variables-and-literals.nz`, all five `text` blocks; the
  three `// error` lines skipped — `let n = 42`, `let half = …`,
  `let input = input.trim()`, `shift x -1`, `let accent: u8 = 'é'`;
  Calls (fixture `tests/fixtures/calls.nz`, all six `text` blocks; the
  `// error` lines `carrier.track (order.id)` (+ its help line) and
  `let port = Some raw?` skipped); Definitions (fixture
  `tests/fixtures/definitions.nz`, four of the five `text` blocks — the
  `let finish_all orders = …` line skipped with its `// error` comment and
  help line because its body is a bare `…` placeholder; the `...` line kept
  and now parses as one ellipsis node); Blocks, Expressions and `in`
  (fixture `tests/fixtures/blocks-expressions-and-in.nz`, both `text`
  blocks — the layout-rule snippet with the `~port:6543` continuation line
  and the multi-line `while` header; no `// error` lines in the section);
  Ownership and Borrowing (fixture `tests/fixtures/ownership-and-borrowing.nz`,
  all eleven `text` blocks; the two `// error` lines skipped —
  `order.total()` with `// error[use-after-move]` and
  `tx.insert(order)?` with `// error[linear-not-consumed]`); Errors and
  Control Flow (fixture `tests/fixtures/errors-and-control-flow.nz`, all
  five `text` blocks; the `let eager = cached.unwrap_or(load_from_disk ())`
  line skipped with its `// error:` comment and help line); Matching
  (fixture `tests/fixtures/matching.nz`, all six `text` blocks; the
  `let state = .Queued` line skipped with its `// error:` comment);
  Collections and Strings (fixture
  `tests/fixtures/collections-and-strings.nz`, all four `text` blocks; the
  `orders.map(fun o -> o.total())` and `let wrong = totals[customer]` lines
  skipped with their `// error` comments); Loops, Recursion and Closures
  (fixture `tests/fixtures/loops-recursion-and-closures.nz`, ten of the ten
  `text` blocks; the `drain queue` line kept with its `// error[not-a-tail-call]`
  comment dropped, and the `let sizes = slots.map(fun slot -> match slot
  with …)` line plus its three `// non-canonical` comment lines skipped —
  the body is a bare `…` placeholder); Local Functions and Tail Calls
  (fixture `tests/fixtures/local-functions-and-tail-calls.nz`, both
  `text` blocks — the `.nzi` interface and the `.nz` body concatenated;
  no `// error` lines in the section); Pipes (fixture
  `tests/fixtures/pipes.nz`, both `text` blocks — the `// non-canonical`
  comments kept as trivia; no `// error` lines in the section); Modules and
  Interfaces (fixture `tests/fixtures/modules-and-interfaces.nz`, all five
  `text` blocks; the `let total &mut self =` line skipped with its
  `// error[interface-mismatch]` comment — its `...` body line kept, giving
  `impl Order` + a Block with one Ellipsis); Traits and Generics (fixture
  `tests/fixtures/traits-and-generics.nz`, all four `text` blocks; no
  `// error` lines in the section); Operators and Equality (fixture
  `tests/fixtures/operators-and-equality.nz`, all four `text` blocks; no
  `// error` lines, and the two `// non-canonical` comment lines kept as
  trivia); Labelled Arguments (fixture
  `tests/fixtures/labelled-arguments.nz`, both `text` blocks — the `.nzi`
  val line and the `.nz` definition concatenated; the
  `let bare = connect "db.local" 6543` line skipped with its `// error`
  comment and help line; the `// non-canonical` comment line kept as
  trivia); Compile Time (fixture `tests/fixtures/compile-time.nz`, the one
  `text` block; no `// error` lines in the section); Storage (fixture
  `tests/fixtures/storage.nz`, the one `text` block; the `// arena freed
  at end of scope` comment-only line kept as trivia); Concurrency (fixture
  `tests/fixtures/concurrency.nz`, all four `text` blocks — the `.nzi`
  interfaces and the `.nz` bodies concatenated; no `// error` lines in the
  section); Interop (fixture `tests/fixtures/interop.nz`, the one `text`
  block; no `// error` lines in the section). Every section of
  `syntax-sketch.md` is done — 22 fixtures))

- [x] **9. Examples in the other design docs become fixtures, one doc per
  session,** the same way as task 8: `interop.md`, `performance.md`,
  `ponko.md`, `principles.md`, `toolchain.md`, `decisions.md` in
  `../docs/design/`. Fixture name: `doc-<file>.nz`. Many `text` blocks in
  these are not Nozomi (directory trees, compiler output, tables): skip those.
  `project-layout.md` is mostly directory trees; skip it. Leave this task
  unchecked until every doc is done. Docs done: `interop.md` (fixture
  `tests/fixtures/doc-interop.nz`, all seven `text` blocks — the
  `// src/…` file-header comments kept as trivia; no `// error` lines in
  the doc); `performance.md` (fixture `tests/fixtures/doc-performance.nz`,
  all eleven Nozomi `text` blocks — the `toml` and `shell` blocks skipped;
  no `// error` lines in the doc); `ponko.md` (fixture
  `tests/fixtures/doc-ponko.nz`, both `text` blocks — the game block and
  the `Velocity`/`integrate` block concatenated; no `// error` lines in the
  doc); `principles.md` (fixture `tests/fixtures/doc-principles.nz`, all
  nine `text` blocks — the `// src/…` file-header comments kept as trivia;
  no `// error` lines in the doc); `toolchain.md` (fixture
  `tests/fixtures/doc-toolchain.nz`, the three Nozomi `text` blocks — the
  `ship_all` example, the draft `.nzi` printout and the `const ROUTES`
  line; the nine diagnostic/`nozomi check --canonical` output blocks are
  compiler output, not Nozomi, and are skipped; the `// src/…` and
  `// draft printed …` header comments kept as trivia); `decisions.md`
  (fixture `tests/fixtures/doc-decisions.nz`, the six current-style
  `text` blocks — the D201-era and D202 puzzle examples, `record_hit`,
  the echo server, the word counter and `wake.nz`; the three older-style
  examples before D157/D196–D198 use `fn`, `pub`, return-type colons and
  `end`, which are not keywords in the lexer, and are skipped as not Nozomi
  as it stands; the `// puzzle.nzi`, `// src/…` and `// nozomi/src/…`
  header comments kept as trivia) — fixture added to `dump_trees`
  permanently. One parser fix, the cause of both initial parse errors:
  **`async fun` was not an atom.** `atom` handles `move fun` (outer
  `Closure` wrapper) but had no `Async` arm, so
  `await task::scope (async fun scope -> …)` failed with "expected a
  statement" and the following `let main` failed as a knock-on. A new
  arm takes `Keyword::Async` when the next token is `fun`/`function`
  into the same outer-Closure shape as `move fun` (D221: `async fun`).
  Structural check via `dump_trees`: `Await > Path > Arg > Parens >
  Path > Closure > Closure` with the `async` token inside the outer
  wrapper, the closure body a `Block > WhileStmt`, `record_hit`'s
  `let guard = … in` an `InBody` with the indented `AssignStmt`s, the
  puzzle blocks as `Def` with nested `let rec go` and `MatchExpr`
  arms, wake's `Jump` with `Guard` and the one-line `IfStmt`. Suite
  stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 10 — `mutations.rs`, no new dependencies.
- [x] **10. Broken input never hangs, crashes or loses text.** Add a test
  `crates/nozomi_syntax/tests/mutations.rs` with no new dependencies: a small
  xorshift random generator with a fixed seed takes each fixture and makes
  2,000 broken versions (delete, duplicate or swap random byte ranges,
  insert random characters from `()[]{}<>|=-:.'"#\n `). For each one, `parse`
  must not panic and `tree.to_text()` must equal the broken input. Print
  the seed and the input of the first failure. Then fix failures, one
  cause per session. Leave this task unchecked until the test passes.
- [x] **11. `nozomi check <file.nz>`.** In `crates/nozomi`: parse the file and
  print each parse error as `file:line:column: error: message`, exit 1 if
  there were errors and 0 otherwise. Read "## Diagnostics" in
  `../docs/design/toolchain.md` first and follow it as far as a parser
  alone can (no type errors exist yet). Add a test that runs it on a good
  and a broken file.
- [x] **12. Formatter, one construct per session.** M0 requires that every
  doc example "formats to itself" (`../docs/design/roadmap.md`, M0 row).
  Add `crates/nozomi_syntax/src/format.rs` with `pub fn format(source: &str)
  -> String`, and a test that `format(fixture) == fixture` for every
  fixture. Read "## `nozomi fmt`" and "## Canonical Form" in
  `../docs/design/toolchain.md` and D67, D198, D204 in `decisions.md`
  first. Session 1: the skeleton, which may return the input unchanged
  for any construct it doesn't handle yet; every later session: make the
  formatter actually own one more construct (indentation, spacing around
  operators, line breaks in calls, `match` arms, …), and add a test with
  badly formatted input for it. Leave unchecked until it handles every
  construct in the fixtures.
- [x] **13. Speed.** M0's target is 5 million lines per second per core.
  Add `crates/nozomi_syntax/examples/bench.rs`: it repeats all fixtures to
  about 1 million lines, parses them, and prints lines per second. Run it
  with `timeout 120 cargo run --release --example bench`. Record the number
  under "Notes From Past Sessions". Each later session: find the slowest
  part, make one optimisation that keeps every test passing, and record
  the new number. Check this off when it reaches 5 million.

  Task 13 done (session 2): **5.09–5.15M lines/sec** (bench: lex ~73ms,
  layout ~23ms, parse ~98ms for 1M lines; 69/69). Progression: 3.63M →
  4.47M (tree::close) → 4.58M (pre-reserving the builder vectors) →
  4.69M (`[profile.release] codegen-units = 1` in the root Cargo.toml;
  LTO was tried too — fat/thin — and dropped as noisier and no better)
  → **5.15M** with two parse-stage changes:
  1. **`Builder` writes each node once** (`tree.rs`): `open` no longer
     pushes a placeholder node and `close` no longer rewrites it — the
     node is pushed at close. `open` returns nothing, `close` returns the
     id; `Frame` carries the kind and a `root` flag instead of the node
     id (the outermost frame's close sets `Builder::root`). The one test
     that used the returned id (`nested_nodes_cover_their_children`) now
     reads `parse.tree.root`. ~4ms.
  2. **`next_text` no longer allocates** (`parser.rs`): it returned a
     `String`, and `declaration` asks for it on every Ident statement —
     now it returns `&'a str` borrowed from the source (the three
     `matches!(…as_str())` call sites lost the `.as_str()`). The biggest
     single win of the session: parse 113ms → 98ms. Keep `next_text`
     allocation-free in later parser work.
  Measurement tips: `xctrace` needs Xcode (absent), so stage timings in
  the bench plus temporary no-op builder hacks in `tree.rs` are the way
  to decompose parse time (parser logic ~73ms vs builder ops ~40ms at
  113ms total). Node census for 1M lines: 13.37M nodes — 5.59M tokens,
  3.50M whitespace, 1.20M `Path` (postfix wraps every atom), the rest
  structural; `children.len() == nodes.len() - 1` always.

- [x] **14. `nozomi fmt <file.nz>`.** In `crates/nozomi/src/main.rs`: a `fmt`
  subcommand that reads the file, calls `nozomi_syntax::format` and writes the
  result back in place ("## `nozomi fmt`" in `../docs/design/toolchain.md`:
  no options, formats broken code too). Tests in `crates/nozomi/tests/`:
  `fmt` rewrites a badly formatted file (put it under
  `crates/nozomi/tests/fixtures/`, not the nozomi_syntax fixture dir) to its
  canonical form, and the output is stable (`format(format(x)) ==
  format(x)`). Done when `scripts/test.sh` passes.
- [x] **15. Machine rewrites the formatter doesn't own yet, one per
  session;** leave this unchecked until every rewrite in "## Canonical
  Form" in `../docs/design/toolchain.md` (the long list around the D-numbers
  D82–D278) is owned or deliberately skipped with a reason written here.
  `format.rs`'s module doc already names the unowned ones: `.iter()`
  removal, `*%`, `? .V`, pipes. Also candidates from that list: `unless c`
  → `if !c`, `Option<User>` → `User?`, `.iter_mut()` before `for`,
  `match &x` → `match x`, `*score = 0` → `score = 0`, `Box::new` around a
  recursive enum's payload, `.clone()` on `Rc` → `.share()`,
  `hash.wrapping_mul(31)` → `hash *% 31`, nested calls → pipe, labelled
  arguments out of declaration order. Each rewrite gets a `format.rs` test
  with a non-canonical input (fixtures format to themselves, so they can't
  hold non-canonical spellings). D293/D307 first. Done when
  `scripts/test.sh format::` passes after each rewrite.
- [x] **16. `nozomi check --canonical`.** In `crates/nozomi/src/main.rs`: a
  `--canonical` flag on `check` that parses the file, formats it, and on a
  difference reports each rewritten region as
  `file:line:column: error[non-canonical]: <message>`, exit 1. Follow
  "## Canonical Form" in `../docs/design/toolchain.md` (the two output
  examples around line 405) as far as a formatter alone can — the parser
  has no symbolic codes, and the formatter's edits are whitespace ranges,
  so one `non-canonical` code naming the pass that rewrote the region is
  the simplest option. Tests in `crates/nozomi/tests/`: exit 0 and no output
  on a canonical file, exit 1 plus one error line per changed region on a
  non-canonical file. Done when `scripts/test.sh check::` passes.
- [x] **17. Fuzz harness.** Add `crates/nozomi_syntax/examples/fuzz.rs`:
  takes a seed and an iteration count as arguments; generates random
  sources — byte-range mutations of the fixtures (the xorshift pattern
  already in `tests/mutations.rs`, seeded from the arguments) plus random
  token soup over the lexer's alphabet with random indentation. For each
  input: `lex` → `layout` → `parse` under `catch_unwind` (no panic),
  `tree.to_text() == input`, and `format` must not panic and must be
  idempotent (`format(format(x)) == format(x)` — the formatter formats
  broken code too). Print a progress count. Done when
  `timeout 60 cargo run --release --example fuzz -- 1 100000` finishes.
- [!] **18. The formatter is idempotent on broken input, one cause per
  session.** **Dropped by the owner on 2026-12-17, not failed:** the
  formatter's passes change with D308–D326, so fixing idempotency now would
  be wasted. Re-plan the fuzz after task 27. (Replaces "24 hours of fuzzing" and the old task 21; decided
  by the owner on 2026-12-13.) The task-17 fuzz harness fails ~6% of
  iterations on every seed, all "format is not idempotent" (no panics, no
  lossless failures). Each session: run
  `timeout 300 cargo run --release --example fuzz -- <seed> 100000`, take
  the shrunk reproducer, find the one cause, add it as a test in
  `format.rs`, fix it, commit. Never run the fuzzer longer than 10 minutes
  in one go, and never start the 24-hour run: **the owner runs the 24-hour
  fuzz themselves**, once this task is done. If a cause needs a design
  decision (e.g. depth×2 re-indent vs "continuation lines keep their
  indent"), write it under Open Questions and move to the next cause.
  Done when `timeout 600 cargo run --release --example fuzz -- 1 500000`
  and the same with seed 2 both exit 0, and `scripts/test.sh` passes.
- [ ] **19. Block comments are trivia.** `/* … */` is not trivia — the
  lexer has only `LineComment`/`DocComment` — so the spacing passes split
  `/* keep */` into `/ * keep *  /` and the pipe pass's comment guard can
  only check the span textually. Make block comments trivia (lexer.rs),
  then a fixture or test can hold one. Done when `scripts/test.sh` passes
  and `format("let x = f /* c */ (y)\n")` keeps the comment untouched.
- [ ] **20. `match_borrow_removal`'s spaced form leaves a double space.**
  `match & x` formats to `match  x`: the whitespace between `&` and the
  operand is a Trivia child *inside* the operand's `Path`, so the operand's
  range starts at the whitespace and the gap check sees an empty gap. Apply
  the effective-start fix from `call_borrow_removal` (task 15, session 17):
  the end is the operand's first non-trivia child's start. Add the spaced-form
  case to `match_borrow_is_removed`. Done when
  `scripts/test.sh match_borrow` passes.

- [x] **21. Fixtures follow the new docs.** The design docs were rewritten
  for D308–D326, so `crates/nozomi_syntax/tests/fixtures/*.nz` (copies of the
  doc blocks, tasks 8/9) are out of date. Regenerate every fixture from the
  current `../docs/design/syntax-sketch.md` (one fixture per `##` section,
  as before; `pipes.nz` becomes `pipes-and-functional-style.nz`) and from
  the other design docs (`doc-*.nz`; `doc-decisions.nz` stays as it is,
  since the decision log keeps old syntax). Skip blocks that show another
  language. Then add a `KNOWN_FAILING: &[&str]` list to
  `tests/fixtures.rs` holding exactly the fixtures that now fail to parse
  or format to themselves, with one comment line each naming the first
  failing construct; the test checks every fixture *not* on the list, and
  also fails if a listed fixture starts passing (so the list only
  shrinks). This list is the owner's decision (D326), not a weakened test.
  Also update `examples/bench.rs` if it names fixtures. Done when
  `scripts/test.sh fixtures` passes, and the Notes list the failing
  constructs grouped by task 22–26.
- [ ] **22. Lexer: `fail`, `deriving`, tagged strings, format specs.** In
  `lexer.rs`: `fail` and `deriving` become keywords (D313, D314). A name
  directly touching a string literal (`sql"…"`, `re"…"`, no space) lexes
  as a tag followed by the string, with `r"…"` still the raw string
  (D316). Check that a hole with a format spec, `"#{n:>5}"`, `"#{x:.2}"`,
  `"#{x:?}"`, stays inside one string token (D315). Add a lexer test per
  construct. Done when `scripts/test.sh lexer::` passes.
- [ ] **23. Parser: `fail`, `deriving`, `for mut`, tagged strings.** In
  `parser.rs` and `tree.rs`: `fail expr` with an optional trailing `if`
  and after `let … else` (D313); `struct Name deriving A, B.C` and the same
  on `enum` (D314); `for mut pattern in expr` (D312); a tagged string as
  an expression node (D316). One parser test each, then remove the
  fixtures that now pass from `KNOWN_FAILING`. Done when
  `scripts/test.sh parser::` and `scripts/test.sh fixtures` pass.
- [ ] **24. Parser and layout: calls, paths and chains.** Methods are called
  by juxtaposition, `.` binds tighter than application, calls without
  arguments have no `()` (D309, D310); `.` is the only path separator and
  `use Rust.ponko.Ctx` keeps foreign spelling (D308); a line starting with
  `.` continues the expression above and ends the previous call's
  arguments (D311, in `layout.rs`: such a line must not open or close a
  block). Much of this may already parse as field access plus
  juxtaposition: write the tests first and check before changing code
  (rule 6). `::` in a path becomes a parse error whose message suggests
  `.`. Update the parser tests that used old syntax only where D308–D311
  make them wrong, naming the D-number in the commit. Done when
  `scripts/test.sh parser::` passes and every fixture held back by these
  constructs is off `KNOWN_FAILING`.
- [ ] **25. Parser: the functional forms.** `.name` and `.a.b` where an
  expression is expected (D320, a lower-case name after a leading `.`;
  `.Pending` stays a variant), `_` inside parentheses as a placeholder
  (D321; the tree marks the enclosing parentheses, the closure itself is
  built later), `x |> .m a` (D322) and `>>` as a binary operator binding
  like `|>` (D322: check the precedence table in the syntax sketch's
  "Operators and Equality" section). Done when `scripts/test.sh parser::`
  passes and these constructs hold no fixture on `KNOWN_FAILING`.
- [ ] **26. Formatter: retire passes for removed rules, one per session.**
  D322 removed the pipe-depth rules (`pipe_canonicalization`), and D309/D310
  changed what `call_spacing`, `atom_paren_removal`, `dot_colon_spacing`
  and `closure_canonicalization` must do. Each session: take one pass from
  `PASSES` in `format.rs`, read the decisions it cites, then delete it or
  update it to the new syntax, with its tests. Leave this unchecked until
  every pass in `PASSES` has been checked against D308–D326 (list the
  checked passes in the Notes).
- [ ] **27. Formatter: old spellings become new ones, one per session.**
  New non-canonical rewrites, each a pass in `PASSES` with tests (the
  task 15 pattern): `a::b` → `a.b` (D308); `x.m(a, b)` → `x.m a b` and
  `x.m()` → `x.m` (D309, D310); `for x in &mut xs` → `for mut x in xs`
  (D312); `return Err e` → `fail e` (D313); `#[derive(…)]` → `deriving`
  (D314); a trailing `Ok ()` after a statement (D318, only where the
  formatter can see the result type in the file, the D256 precedent).
  Leave this unchecked until every rewrite is done and
  `KNOWN_FAILING` is empty; then M0's "every doc block formats to itself"
  holds again under D326.

- [x] **28. Rename to Nozomi (D339).** Done 2026-12-17 at the owner's
  request, with `AGENTS.md` and `scripts/`: crates `nozomi_syntax` and
  `nozomi`, binary `nozomi`, fixtures and accepted extension `.nz`, env var
  `NOZOMI_TEST_TIMEOUT`, repo folder `nozomi/`. `logs/` keeps the old name.

## Open Questions

Design questions the docs didn't answer. Each has a `// DESIGN-Q:` comment
in the code. The project owner decides these.

- (none open)

Open (awaiting the owner):

- **`main` with a list.** `let main (paths: Vector<String>) = …` takes every
  argument that is left. D317 doesn't mention it. `// DESIGN-Q` in `eval.rs`.
- **A module named like its type.** `Set` means the type `Nozomi.Set.Set`. The
  library does this for `Set`, `Heap` and `Deque`; a program's own modules
  don't. `// DESIGN-Q` in `link.rs`.
- **`take` and `skip` on a Vector variable.** The docs have them on
  iterators only. For elements that aren't `Copy`, `nozomi build` lets them
  consume the Vector. `// DESIGN-Q` in `lower.rs`.
- **Zero padding and hex in format specs.** The interpreter and `build`
  accept `#{n:05}` and `#{n:x}`, which D315 doesn't list, and `#{-5:05}`
  prints `000-5`.
- **Display's method.** `#{x}` uses `Display` (D94), but the docs don't
  name Display's method. The stand-in is `impl Display for T` with
  `let fmt &self = "…"` returning a String; the interpreter calls it.
- **Debug without deriving.** `#{x:?}` works on every type; the docs don't
  say whether `Debug` must be derived.
- **`<` on floats.** D92 removes only `==` from floats, so the checker
  allows `<` on them, and `sort`/`max` (which need a total order) refuse
  floats.
- **Floats with no type.** D24 says integer literals have no default type;
  nothing says what `let x = 0.5` is when nothing else decides. The checker
  accepts it (the interpreter uses f64) and doesn't report it.
- **`nozomi check` and type errors.** `toolchain.md` puts type errors in
  `check`, but `check` uses `nozomi_syntax`'s parser and its tests pass
  files that aren't well-typed programs (`check-good.nz` calls methods on
  values of unknown type). Until the owner decides, type errors come from
  `nozomi types` and `nozomi run`.
- **A counted loop needs a typed bound.** With no default integer type,
  `for _ in 0..10` is `annotation-needed`, since nothing fixes the type of
  `0` and `10`; the test programs write `let steps: u32 = 10` first.
- **u64 above i64's maximum.** The interpreter holds integers as i64, so a
  `u64` above 2^63 - 1 traps as an overflow. The native backends won't
  have this limit.
- **Range syntax.** The design docs don't define one. The interpreter
  accepts Rust's `a..b` and `a..=b` (the research pages write them that
  way) for `for` loops and slicing. `// DESIGN-Q` in `ast.rs`.
- **The standard library stand-ins.** So programs can run before the std
  exists, `crates/nozomi_compiler/src/builtins.rs` implements a small set in
  Rust (`STAND_INS` lists them: `print`, `String`/`Vector`/`Map` basics,
  `map`/`filter`/`fold`, Option/Result helpers, `Fs.read`). Each is to be
  replaced by the owner's std; none is a design decision.
- **Display of aggregates.** `"#{x}"` on a struct, enum, list or map prints
  the debug form in the interpreter; the checker will require a Display
  impl. Debug output writes variants as Nozomi does: `Err (TooBig 500)`.
- **Implicit `Ok ()` (D318) before types exist.** The interpreter treats a
  function whose body uses `?` or `fail` as returning a Result, so a body
  ending in a statement returns `Ok ()`. The checker will decide this from
  the result type instead.

- **Does a `.clone()` on a field or chain whose element type is an
  `Rc`/`Arc` keep its spelling?** `rc_clone_removal` (task 15, session 21)
  rewrites only a `.clone()` whose receiver is a single name the file binds
  to an `Rc`/`Arc` (annotation or `Rc::new`/`Arc::new` value); a field or
  chain (`self.texture.clone()`, `make ().clone()`) keeps its spelling,
  because the formatter cannot see the field's type (the D256
  syntactic-guard precedent). One `// DESIGN-Q:` comment in `format.rs`.
- **Does a `.into()` whose target is not the binding's annotation keep its
  spelling?** `into_removal` (task 15, session 20) rewrites only a
  `.into()` whose owner's annotation is exactly one token (`String`,
  `u32`); an unannotated binding (`let x = y.into()` — the target comes
  from inference), a generics annotation (`Vector<u32>` — a `Generics`
  node), an optional annotation (`String?` — two tokens) and a call
  argument (the parameter type is in the `.nzi`) keep their spelling,
  because the formatter cannot see the target elsewhere. The D256
  syntactic-guard precedent is the basis. One `// DESIGN-Q:` comment in
  `format.rs`.
- **Does a `Box::new` around a non-payload value keep its spelling once the
  file declares a recursive enum?** `box_new_removal` (task 15, session
  19) removes every `Box::new` in a file that declares a recursive enum,
  because the formatter cannot see which values are payloads (the D256
  syntactic-guard precedent). D278 says "a `Box` payload is built … without
  `Box::new`" — a std `Box` around another type may still want the
  spelling. One `// DESIGN-Q:` comment in `format.rs`.
- **Does `std::Option<User>` rewrite to `std::User?`?** `optional_type_removal`
  (task 15, session 15) rewrites only a bare `Option<User>`; an `Option`
  preceded by `::` is a path segment (`std::Option<User>`) and keeps its path,
  because `std::User?` would read as the optional `std::User` (a different
  type). The docs spell only the bare `Option<User>`. One `// DESIGN-Q:`
  comment in `format.rs`.
- **Do `move function` / `async function` and a swapped operator closure
  rewrite?** `closure_canonicalization` (task 15, session 14) rewrites the
  inner closure of a `move fun` / `async fun` to `function` (no doc example
  spells the combination), and keeps a swapped pair (`fun a b -> b - a`)
  because `(−)` takes its arguments in order and there is no currying
  (D145) — but "only applies an operator" could mean the swapped pair too.
  Two `// DESIGN-Q:` comments in `format.rs`.
- **Does a raw-pointer write keep its `*`?** D276 says `*` remains for raw
  pointers, but the formatter cannot see types, so `deref_assign_removal`
  (task 15, session 8) rewrites every single-identifier `*x = …` target,
  including a raw-pointer write (`*ptr = 0` → `ptr = 0`). There is a
  `// DESIGN-Q:` comment in `format.rs`; the owner may want a guard (e.g.
  only rewrite when the name carries a non-pointer annotation, or never
  rewrite inside `unsafe`).
- **Which blank lines does the canonical form want?** `toolchain.md` hands
  blank lines to the formatter but no example spells a rule; the formatter
  collapses runs of empty lines to one and removes an EOF blank line
  (`format.rs::blank_lines`, DESIGN-Q). The owner may want blank lines
  required or forbidden between items.
- **Does a trailing comment count toward the 80 columns** when the formatter
  joins a statement `if` onto one line (D307)? It counts today
  (`format.rs::statement_if_lines`, DESIGN-Q).
- **Canonical operator spacing when touching?** D210 allows "a space on both
  sides or on neither" for a binary operator; the formatter (task 12, pass 0)
  normalises the touching spelling to one space on both sides, since every
  fixture writes both sides. There is a `// DESIGN-Q:` comment in
  `format.rs`; the owner may prefer to keep the author's touching spelling.
- **Does a dotted pipe-step callee stay a call when the method resolves?**
  `pipe_canonicalization` (task 15, session 11) rewrites `f (g.x (…))`
  chains to pipes whatever `g.x` is; D223's method-vs-function question is
  a type question the formatter cannot answer, so the dotted step is
  treated as a call. There is a `// DESIGN-Q:` comment in `format.rs`.
- **Canonicalising a nested-region `let … in` whose region runs to the
  block end?** D203 wants `in` only when its body is a nested region
  shorter than the rest of the block; `let_in_canonicalization` (task 15,
  session 12) removes such `in`s but leaves the region indented, since a
  dedent has no doc example. There is a `// DESIGN-Q:` comment in
  `format.rs`; the owner may want the dedent rewrite.
- **`...` as its own Punct/NodeKind?** The design docs use `...` as a body
  placeholder (e.g. the Definitions section). Task 8 parses three touching
  dots as a single Variant node in `parser.rs::atom`; the owner may prefer a
  dedicated `Punct::DotDotDot`/`NodeKind::Ellipsis`.
- **Which keywords may name definitions?** `let_statement`'s scan and
  `name_and_generics` now accept `Keyword::Next` (a function named `next`,
  the iterator method). The docs don't say which other keywords may be
  names; there is a `// DESIGN-Q:` comment in `parser.rs::name_and_generics`.

Decided:

- **Layout: NEWLINE before DEDENT.** Always: every logical line ends with
  NEWLINE, then any DEDENTs (Python's rule). Decided by the owner on
  2026-12-12; implemented in task 7b.

## Notes From Past Sessions

- Task 15, session 12 interrupted: **`let … in` ↔ plain `let`
  (D202/D203/D206)**. New `let_in_canonicalization` pass in
  `format.rs` (~358 lines, uncommitted), run after
  `literal_suffix_removal`; it walks `Block` nodes, applies the D206
  expression-only-body test, removes/adds `in` accordingly, keeps
  nested-region `InBody`s and same-line `in` bodies, skips `let … else`.
  Left with a DESIGN-Q comment: canonicalising a nested-region `let … in`
  whose region runs to the block end needs a dedent (no doc example).
  Fixture `doc-decisions.nz` was updated (puzzle.nz's `in`s removed).
  **Suite fails 80/81**: `errors-and-control-flow.nz` does not format to
  itself — the fixture still keeps `in` on `let load path` lines the pass
  strips. Next session: finish the fixture updates, resolve or keep the
  DESIGN-Q, delete the throwaway `examples/probe.rs`/`probe2.rs`, then
  commit.

- Task 13, session 1 done: `crates/nozomi_syntax/examples/bench.rs` —
  concatenates all 28 fixtures (1057 lines/pass, newline-separated, no
  trailing-newline files get one), repeats to ≥ 1 million lines (923x →
  1,000,532 lines), runs the pipeline stage by stage and prints
  lines/sec. Run: `timeout 120 cargo run --release --example bench`.
  Baseline: total 3.63M lines/sec (lex 13.5M, layout 43.5M, parse+tree
  5.6M; 13.4M tree nodes). One optimisation this session:
  `tree.rs::close` did a temporary `Vec` per close (`split_off` +
  `extend_from_slice`); now it extends `children` straight from the buffer
  slice and truncates, keeping the `push(frame.node)` — 13M fewer
  allocations. New number: total **4.47M lines/sec** (parse+tree stage 8M;
  lex 13.3M and layout 46M unchanged). Suite stays 69/69.
  Next: task 13 continues — lex is now the slowest standalone stage (75ms
  of 224ms); find one optimisation there (check the lexer's per-token hot
  path), then the parse stage if still under 5M total.

- Task 9, `toolchain.md` done: fixture `tests/fixtures/doc-toolchain.nz` —
  the three Nozomi `text` blocks concatenated (the `ship_all orders carrier
  ~(dry_run = false)` example with its indented `for` loop and `...`
  body, the draft `.nzi` printout — `impl Order` with three indented
  `val` lines and the top-level `val ship_all : _ -> _ ->
  ~dry_run:bool = false -> Result<u32, _>` line — and the
  `const ROUTES: RouteTable = parse_routes (input_bytes …)` line). The
  other nine `text` blocks are diagnostic output (`nozomi check`,
  `nozomi check --canonical`) and were skipped; the `// src/…` and
  `// draft printed …` header comments kept as trivia.
  **Passed lossless/no-error and was structurally correct with zero
  fixes** — the third doc needing none. Verified via `dump_trees`
  (fixture added there permanently): `Def` with DefName, two `Param`s and
  a `LabeledParam` (`~(dry_run = false)`), `DefBody > Block > ForStmt`
  (Pattern, `Prefix` for `&mut orders`, indented body `Block` whose `...`
  is `Path > Variant`/Ellipsis, the Definitions-section shape); `ImplItem`
  with a `Block` of three `ValLine`s (TypeArrow chains, `TypeRef` for
  `&self`, `_` as plain tokens/idents); the top-level `ValLine` with a
  TypeArrow chain containing a `LabeledParam ~dry_run:bool = false` (its
  default `false` parses as a Path atom — pre-existing shape) and
  `Generics` for `Result<u32, _>`; `ConstItem` with `Type`,
  Path(parse_routes) + `Arg > Parens > Path(input_bytes) + Arg(string)`.
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 9, `decisions.md` — check how many `text` blocks it has and
  which are Nozomi; fixture `doc-decisions.nz`. Note: `decisions.md` is a
  decisions table — most blocks may be tables or prose, so possibly zero
  Nozomi fixtures; if none, say so under the task and check task 9 off.

- Task 9, `principles.md` done: fixture `tests/fixtures/doc-principles.nz`
  — all nine `text` blocks concatenated (the `game.nzi/.nz` pair, the
  overflow/`*%`/unsafe block, `report.nzi/.nz`, `const CRC_TABLE`,
  `shapes.nzi` val line, `shapes.nzi/.nz` trait pair, the match/`?`-label
  block, `order.nzi/.nz` ship_all, the pricing block); the `// src/…`
  header comments kept as trivia; no `// error` lines in the doc.
  **Passed lossless/no-error and was structurally correct with zero
  fixes** — the second doc needing none. Verified via `dump_trees`
  (fixture added there permanently): ImplItem > ValLine with TypeRef >
  FieldView (`&mut self { log }`) and TypeArrow chains; ImplItem > Defs
  with Receiver/Param; `let tick` Def > Block > ForStmt (Prefix, indented
  body Block); LetStmt with BinOp; LetStmt > Path > Unsafe; Def > Block
  with LetStmts, ForStmt and the juxtaposed `most_common words 10` Arg;
  ConstItem > TypeArray; ValLine > Generics + TypeArray/TypeArrow/
  TypeOptional; two TraitItems (`default val describe` ValLine, Def >
  Receiver + string DefBody); `carrier.print_label(order)?` with trailing
  Question; `order.region() ? .NoCarrier order.home()` as Question >
  Variant (D259); MatchExpr with three Arms; ValLine with a LabeledParam
  inside a TypeArrow chain and a Def with LabeledParam params, its
  `...` body as Variant/Ellipsis in a Block; `subtotal` Def with a
  Closure inside an Arg and a chained Member; `let swap (a, b)` with
  Params and a Tuple body. Suite stays 42/42. Standing note:
  pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 9, `toolchain.md` — check how many `text` blocks it has and
  which are Nozomi; fixture `doc-toolchain.nz`.

- Task 9, `ponko.md` done: fixture `tests/fixtures/doc-ponko.nz` — both
  `text` blocks concatenated (the Ponko game block and the `Velocity`
  struct + `integrate` block); no `// error` lines in the doc. Two parser
  fixes, one cause each, both general:
  1. **parser.rs turbofish.** `query::<(&mut Transform, &Velocity)>()`
     failed: the `>` of the turbofish was read as a comparison operator
     ("a comparison does not chain"). `postfix`'s `::` arm and `atom`'s
     `::`-segment loop now call `self.generics()` when the next token is
     `<` (D14/D64), so `::<…>` is a `Generics` node, not a BinOp.
  2. **layout.rs `boundary`, same-depth lines inside brackets.** The
     `move fun (ctx: &mut Ctx) ->` line (same indent as the `let mut crab`
     above it) was absorbed as a juxtaposed `Arg` of that LetStmt, because
     inside brackets layout emitted no NEWLINE and `starts_argument`
     claimed `move`. The layout rule says "a line at the same depth starts
     a new statement", so `boundary` now emits a NEWLINE for a same-depth
     line inside brackets (unless it starts a chain). Knock-on: the
     `function` arm loop in `closure()` had to pass over NEWLINEs between
     arms (arms are one per line, and the arm-to-arm lines are same-depth
     inside `.map(`); it now skips them before testing for `|`.
  Verified via `dump_trees` (fixture added there permanently): the setup
  closure body is a Block with `let sprite`/`let mut crab` LetStmts and the
  `move fun …` as a sibling `Path > Closure` (outer `move` wrapper, inner
  `fun` Closure with Params and Block — the same shape as
  `button.on_click(move fun …)` in the loops fixture); the turbofish is
  `Path > … > Generics` followed by the empty-call `Arg`; ForStmt with
  TuplePattern and an indented body Block. Suite stays 42/42. Standing
  note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 9, `principles.md` — check how many `text` blocks it has and
  which are Nozomi; fixture `doc-principles.nz`.

- Task 9, `performance.md` done: fixture `tests/fixtures/doc-performance.nz`
  — all eleven Nozomi `text` blocks concatenated (the `toml` and the two
  `shell` blocks are not Nozomi; the `// src/…` header comments kept as
  trivia; no `// error` lines in the doc). **Passed lossless/no-error and
  was structurally correct with zero fixes** — the first doc needing none.
  Verified via `dump_trees` (fixture added there permanently): Attribute for
  `#[layout(soa)]` (top-level sibling of the StructItem, swallowing the
  trivia before it — pre-existing shape), StructItem > Block > Field, a
  ForStmt whose `par` token sits inside the ForStmt (concurrency precedent),
  ConstItem > Type > TypeArray, `let extend_from_slice &mut self items` as
  Def > Receiver + Param with an IfStmt body (Unsafe arm, else ForStmt),
  `let rec sum_to n acc` Def, `let fits s p` with the nested `let rec go`
  Def > DefBody > Block and BinOp(||) > MatchExpr with three TuplePattern
  Arms, `let decoded … try_collect()?` with a trailing Question wrapping
  the whole call, EnumItem with `from` EnumVariants, `let async read_header`
  Def > DefBody > Block with Await + Question and `Ok (Header::parse
  bytes?)` as Path + Arg with a nested Question inside the Parens, the
  kernels `let dot a b` Def with `f32::from sum` as sibling Path+Arg (D206),
  the FNV loop with `*%` as one lexer token and `^` as BinOp, and
  `let item = unsafe items.get_unchecked(i)` as LetStmt > Path > Unsafe.
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 9, `ponko.md` — check how many `text` blocks it has and which
  are Nozomi; fixture `doc-ponko.nz`.

- Task 9, `interop.md` done: fixture `tests/fixtures/doc-interop.nz` — all
  seven `text` blocks concatenated (extern import + struct + `let open`,
  db.nzi, `impl Drop`, checksum.nzi/.nz, the glam block, the regex block,
  image.nzi/.nz); the `// src/…` and `///`/`// SAFETY:` comments kept as
  trivia; no `// error` lines in the doc. Three parse errors, one cause
  each of two fixes, both general:
  1. **Pointer types were not handled.** `type_inner` had no `*` arm, so
     `*mut sqlite::sqlite3` (struct field) and `*const u8 -> usize -> u32`
     (val line) failed at the type. New `NodeKind::TypePtr` in `tree.rs`;
     `parser.rs::type_inner` gained a `Some(Punct::Star)` branch shaped
     like `TypeRef` (`*`, `Keyword::Mut`/`Keyword::Const` via `take_kw`,
     optional lifetime, then `type_inner`). D276 ("`*` remains for raw
     pointers") is the doc basis; the docs don't give the node a name,
     so `TypePtr` follows the `TypeRef` precedent — no DESIGN-Q needed.
  2. **`name_and_generics` stopped at `::`.** It took one ident, so the
     `::sqlite3` segment of `*mut sqlite::sqlite3` leaked into the struct
     Block as a stray `Path`. It now consumes `ident (:: ident)*` — the
     same shape `atom` builds for expressions — before the generics
     check. (A bare `sqlite::sqlite3` type without `*` would have hit the
     same bug; no earlier fixture needed one.)
  Verified via `dump_trees` (fixture added there permanently): Field >
  TypePtr containing the whole `*mut sqlite::sqlite3`, ValLine > TypePtr >
  TypeArrow chain for `checksum`, ImplItem for `impl Drop`, Attribute for
  `#[export(c)]`, `...` bodies as Variant/Ellipsis, UseItems, ExternItem.
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 9, `performance.md` — check how many `text` blocks it has and
  which are Nozomi; fixture `doc-performance.nz`. Also note: the fixture
  test (`fixtures.rs`) only checks lossless/no-errors/File-root; the
  structural check happened via `dump_trees` as in every past session.

- Task 8, section 22 done (last section of `syntax-sketch.md`, so task 8
  is checked off): "## Interop" fixture `tests/fixtures/interop.nz` (the
  one `text` block; no `// error` lines). One fix: **raw strings
  `r"…"` (D53) were not lexed** — `r` came out as an ident token and the
  string as a second token, so `(Regex::new r"id-\d+").expect(…)` split
  and the closing `)` raised "expected a statement". `lexer.rs::step`
  now takes `r` followed by `"` as a raw string (same shape as the
  existing `b"` case). The second error (the ` in` of `let len = … in`)
  was a knock-on of the same split, not a separate bug. Structure verified
  via `dump_trees` (fixture added there permanently): ValLine ×2, UseItem,
  ExternItem for `extern import "zlib.h" as zlib`, Def > DefBody > Block >
  LetStmt with `InBody` empty and the `in` body a sibling Path in the
  block (the D206 shape from section 13), Attribute for
  `#[export(c, cpp)]`, Unsafe call with juxtaposed args. Suite stays 42/42.
  Next: task 9 — fixtures from `../docs/design/interop.md` first
  (`doc-interop.nz`); check what `text` blocks it has and which are Nozomi.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.

- Task 8, section 21 done: "## Concurrency" fixture
  `tests/fixtures/concurrency.nz` (all four `text` blocks; the `// src/…`
  file-header comments and the inline `// each child borrows its url`
  comment kept as trivia; no `// error` lines). **Two parser/layout fixes
  were needed**, and both are general:
  1. **layout.rs `boundary`**: it returned early whenever `self.depth > 0`
     (inside brackets), so an indented closure body inside a call's parens
     never got an INDENT and the closing `)` line never ended the logical
     line (`await task::scope (fun tasks ->` bodies parsed as juxtaposed
     arguments, and the `)` line raised `expected a statement`). Added two
     D204 exceptions inside that branch: a line whose last token is an
     opener (`=`/`->`/`then`/`else`/`with`/`in`) **or a loop/item header**
     (`Self::opens_block`, so `for … in …` and `while …` inside parens
     open their bodies too) opens a block when the next line is deeper;
     and a line that dedents and closes every open bracket (`closes_brackets`
     helper) emits NEWLINE/DEDENTs, so the `)` of
     `db.transaction(fun tx -> …\n)?` ends the block. Now `task::scope`,
     `for url in urls` and `while true` bodies inside a call's parens are
     Blocks, and `talk`'s match arms parse with `| Ok () -> ()` patterns.
  2. **parser.rs `pattern`**: constructor patterns with a payload (`Ok ()`
     arm heads, `Ok (bytes)` let patterns) were not handled; both the
     `.`-variant and plain branches now parse a `(`…`)` payload after the
     bound name (D182). `Ok ()` patterns are Pattern > Token + TuplePattern.
  Verified via `dump_trees` (fixture added there permanently after
  storage.nz). Suite stays 42/42. Standing note: pre-existing dead-code
  warnings for `CALL`/`PREFIX` in parser.rs.
  Next: task 8, section 22 — "## Interop" (starts at line 1900 of
  `syntax-sketch.md`; check where it ends and how many `text` blocks it
  has).

- Task 8, section 20 done: "## Storage" fixture
  `tests/fixtures/storage.nz` (the one `text` block; no `// error` lines).
  Passed lossless/no-error and was structurally correct with **zero fixes**
  — the fifth section needing none. Verified via `dump_trees` (fixture added
  there permanently): three LetStmts (the `let names: Vector<String> = []`
  with TypeAnnot > Generics and an empty Array value; `let mut words:
  Vector<&str, &Arena> = Vector::new_in arena` with a two-arg Generics and
  a Path argument; `let arena = Arena::new ()` as Path(Arena::new) + sibling
  Arg > Parens, the D206 juxtaposed shape), `words.push("hi")` as Path >
  Member > Arg, the comment-only deeper line `// arena freed at end of
  scope` stays trivia before the next statement, and `buffer.try_push(byte)?`
  as Path > Member > Arg plus a sibling Question. Suite stays 42/42. Standing
  note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 21 — "## Concurrency" (starts at line 1785 of
  `syntax-sketch.md`; check where it ends and how many `text` blocks it has;
  the section introduces `let async` and `async` result types, so grep the
  parser for `Keyword::Async`).

- Task 8, section 19 done: "## Compile Time" fixture
  `tests/fixtures/compile-time.nz` (the one `text` block; no `// error`
  lines). Passed lossless/no-error and was structurally correct with
  **zero fixes** — the fourth section needing none. Verified via
  `dump_trees` (fixture added there permanently): Attribute for
  `#[derive(Debug, Clone, Eq, Hash)]`, StructItem > Block > Field for
  `struct TileId` with the indented `value: u32` field, and two ConstItem
  — `const CRC_TABLE: [u32; 256] = crc32_table ()` gives Type > TypeArray
  with a nested Path for `u32`, then Path(crc32_table) + Arg > Parens
  (empty arg, the D206 juxtaposed-call shape); `const ROUTES:
  RouteTable = parse_routes (input_bytes "data/routes.csv")` gives
  Path(parse_routes) + Arg > Parens > Path(input_bytes) + Arg(string
  literal), the nested-call shape from earlier sections. Suite stays
  42/42. Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 20 — "## Storage" (starts at line 1766 of
  `syntax-sketch.md`; check where it ends and how many `text` blocks it
  has): fixture `storage.nz`, skip `// error` lines and non-Nozomi blocks.

- Task 8, section 18 done: "## Labelled Arguments" fixture
  `tests/fixtures/labelled-arguments.nz` (both `text` blocks; the
  `let bare …` line + `// error` comment skipped, the `// non-canonical`
  comment kept as trivia). Passed lossless/no-error and was structurally
  correct with **zero fixes** — the third section needing none. Verified via
  `dump_trees` (fixture added there permanently): ValLine > TypeArrow >
  LabeledParam with types *and* defaults inside (`~port:u16 = 5432` — same
  shape as the `~dry_run:bool = false` LabeledParam from the Modules section;
  the default `secs 5` is Path + Arg, the D289 juxtaposed-call shape),
  `let connect host ~port ~timeout =` as Def > DefName + Param +
  LabeledParam ×2 + DefBody > Block > Path > Variant for `...`, and all
  four calls as Path(connect) + Arg with the `~name:value` label tokens
  flat in nested Args (the blocks-expressions `~port:6543` precedent) and
  `~timeout:(secs 1)` as Parens > Path + Arg. Suite stays 42/42. Standing
  note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 19 — "## Compile Time" (lines 1748–1765 of
  `syntax-sketch.md`): fixture `compile-time.nz`, one `text` block with a
  `#[derive]` attribute, a struct and two `const` lines; `const` may not
  parse yet (grep the parser for `Keyword::Const`).

- Task 8, section 17 done: "## Operators and Equality" fixture
  `tests/fixtures/operators-and-equality.nz` (all four `text` blocks; no
  `// error` lines, and the `// non-canonical` comment lines kept as
  trivia — valid lines, Pipes precedent). Passed lossless/no-error and
  was structurally correct everywhere with **zero fixes** — the second
  section needing none (first: traits-and-generics). Verified via
  `dump_trees` (fixture added there permanently): Attribute for
  `#[derive(Copy, Eq)]`, StructItem > Block > two Fields (indented field
  lines work — same machinery as earlier structs), LetStmts with Pattern
  + TypeAnnot + BinOp, Prefix for `!is_open`/`!mask`, `0b0000_1111` as
  one lexer token, `(mode << 4) || low` with the BinOp inside Parens,
  `^` as BinOp, the `let dot a b` Def with nested LetStmt/ForStmt
  (TuplePattern, indented body Block) and `f32::from sum` as sibling
  Path+Arg (D206 shape), `Relaxed::from 0.0` juxtaposed call, chained
  `prices.fold(0, (+))` where the bare `(+)` parses through the
  pre-existing `operator_ref_ahead` arm into `Path > OperatorRef` — no
  new work needed — and both `fun` closures with their Param lists.
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 8, section 18 — "## Labelled Arguments" (lines 1708–?
  of `syntax-sketch.md`, check where it ends): fixture
  `labelled-arguments.nz`, skip `// error` lines and non-Nozomi blocks.

- Task 8, section 16 done: "## Traits and Generics" fixture
  `tests/fixtures/traits-and-generics.nz` (all four `text` blocks; no
  `// error` lines). Passed lossless/no-error immediately **with zero
  parser fixes** — the first section needing none. Verified via
  `dump_trees` (fixture added there permanently): TraitItem with ValLines
  (the `default val describe` line parses through `val_line`, which already
  takes the `default`/`package` modifier per D179 — no extra handling
  needed), `let describe &self = …` as a Def with Receiver and a string
  DefBody, StructItem > Field, ImplItem with Receiver, the `val largest
  <T: Shape> : &[T] -> &T?` ValLine with a Generics node and TypeArray /
  TypeArrow / TypeOptional chains, `let largest shapes =` + indented body
  as Def > DefBody > Block with a two-Param Closure, and the `impl Vector`
  body block with `self.reserve(items.len())`, an `if T::IS_COPY then` /
  `else` IfStmt whose branches are indented Blocks (Unsafe; ForStmt with
  its own body Block), plus `let shape: &dyn Shape = dyn &circle` as
  LetStmt > Pattern > TypeAnnot + Path(Type `dyn`) and
  `Display::to_string distance` as Path + Arg. Suite stays 42/42.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 17 — "## Operators and Equality" (lines 1637–1707
  of `syntax-sketch.md`): fixture `operators-and-equality.nz`, skip
  `// error` lines and non-Nozomi blocks.

- Task 8, section 15 done: "## Modules and Interfaces" fixture
  `tests/fixtures/modules-and-interfaces.nz` (all five `text` blocks; the
  `let total &mut self = // error[interface-mismatch]` line skipped, its
  `...` body kept). Lossless and error-free immediately, but `package val
  reindex : &mut self -> ()` parsed as a stray `Path` (`package`) plus a
  separate `ValLine`: `declaration` only routed on `Keyword::Val`, so a line
  starting with the ident `package` fell through to `statement()`. Fix: a
  new arm in `declaration` routes `package`/`default` idents to `val_line`
  (which already skips the modifiers) when the *next event* is the `val`
  keyword; a bare name without `val` keeps its normal path. Everything else
  in the section was structurally correct with no fixes, verified via
  `dump_trees` (fixture added there permanently): ValLine ×5 in the `.nzi`
  impl (with `TypeArrow` chains, `TypeRef` for `&self`/`&mut self`,
  `TypeTuple` for `()`), StructItem with Fields for `Item` and abstract
  `Order`, EnumItem with EnumVariants, six Defs in the `.nz` impl (incl.
  `StructLit` for `Self { id, items: [], status: .Pending }`, Receiver, and
  `...` as one Variant/Ellipsis node), the top-level draft `val ship_all`
  ValLine with `LabeledParam ~dry_run:bool = false` and `Generics` for
  `Result<u32, _>` (`_` lexes as an ident), two UseItems, `Map::new ()`,
  and `by_id[order.id] = order` as Path(Index) + sibling AssignStmt —
  the pre-existing statement shape, unchanged. Suite stays 42/42. Standing
  note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 16 — "## Traits and Generics" (lines 1566–1636 of
  `syntax-sketch.md`): fixture `traits-and-generics.nz`, skip `// error`
  lines and non-Nozomi blocks. Note: the section introduces `trait`, which
  `declaration` already routes to `trait_item`; check `default val` bodies
  and associated types.

- Task 8, section 14 done: "## Pipes" fixture `tests/fixtures/pipes.nz`
  (both `text` blocks; the `// non-canonical` comments kept as trivia — the
  non-canonical lines are valid Nozomi, unlike the bare-`…` placeholders of
  earlier sections). One parser fix, no lexer/layout work:
  **the precedence table contradicted D149.** `expression` recurses with
  `prec + 1` and loops while `prec >= min`, so larger numbers bind tighter.
  The old table had `MUL=3 … CARET=6, PIPE=7, COMPARE=8, AND=9, OR=10`,
  which made `|>` bind *tighter* than arithmetic (`base + (fee |> …)`)
  and *looser* than comparisons (`price |> (… == expected)`). Renumbered:
  `COMPARE=3, AND=4, OR=5, PIPE=6, MUL=7, ADD=8, SHIFT=9, CARET=10` —
  arithmetic tighter than `|>`, `|>` tighter than comparisons and
  `&&`/`||`, and each group's internal order unchanged. Chains now parse
  as flat `Path` + sibling `BinOp`s (the representation `expression`
  already used); D149's two examples group correctly. Note for the
  "Operators and Equality" section (task 8 section 15): the arithmetic
  internal order (`MUL < ADD < SHIFT < CARET`) keeps its pre-existing
  (inverted-from-OCaml) shape — no fixture constrains it yet; revisit if
  that section's examples need otherwise. Fixture added to `dump_trees`
  permanently. Suite stays 42/42. Standing note: pre-existing dead-code
  warnings for `CALL`/`PREFIX`.
  Next: task 8, section 15 — "## Modules and Interfaces" (lines 1415–1565
  of `syntax-sketch.md`): fixture `modules-and-interfaces.nz`, skip
  `// error` lines and non-Nozomi blocks.

- Task 8, section 13 done: "## Local Functions and Tail Calls" fixture
  `tests/fixtures/local-functions-and-tail-calls.nz` (both `text`
  blocks concatenated; no `// error` lines). One parser fix:
  **`definition` ignored a trailing `in`.** `binding` takes `let … = … in
  body` (D202/D206), but `let rec find p = … in` goes through
  `definition`, which closed the Def before the `in`, so `in` hit
  "expected a statement". `definition` now consumes a trailing `in`
  after the DefBody, taking an `InBody` node the same way `binding`
  does. Here the `in` is alone at the end of the line, so `InBody` is
  empty and `find 1` stays a sibling in cost's Block — correct per D206
  ("when the next line isn't deeper, the body is the rest of the
  enclosing body"). Not added to `definition_tail` (no fixture needs
  it); add it there if an `and … = … in` appears later. Everything else
  in the section parsed correctly with no further fixes, verified via
  `dump_trees` (fixture added there permanently): two `ValLine` with
  `TypeRef > TypeArray/TypeArrow`, `let fits s p` as `Def > DefBody >
  Block` with `LetStmt` for `let mut seen = Vector::filled p '?'`,
  nested local `Def` for `let rec go i`, its body `BinOp(||) > MatchExpr`
  with three `Arm`s (`TuplePattern`, multi-line arm body `Block` with
  Index/AssignStmt, `go (i + 1)` Arg), and `go 0` as sibling Path+Arg.
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 8, section 14 — "## Pipes" (lines 1353–1414 of
  `syntax-sketch.md`): fixture `pipes.nz`, skip `// error` lines and
  non-Nozomi blocks.

- Task 8, section 12 done: "## Loops, Recursion and Closures" fixture
  `tests/fixtures/loops-recursion-and-closures.nz` (ten `text` blocks; the
  `drain queue` line kept with its `// error` comment dropped, the
  `let sizes = … match slot with …` line + its `// non-canonical` comments
  skipped — bare `…` placeholder). Three parser fixes:
  1. **`paren_group` only closed on `)`.** `fun { x, .. } -> x` (a closure
     pattern parameter, D186) ate the arrow and the call's `)`, so the
     closure reported "expected `->`". `paren_group` now picks the closer
     matching the opener (`)`/`]`/`}`), counting nested `(`/`[`/`{`.
  2. **`next` is a keyword.** `let next &mut self =` inside `impl Iterator`
     made the definition scan see `Keyword::Next` (not `Ident`) and take
     the binding path. The scan and `name_and_generics` now accept
     `Keyword::Next` as a name (DESIGN-Q left: which keywords may be
     names). Now `Def > DefName > Receiver > DefBody > Block`.
  3. **`and` tails were siblings of `Def`.** `tree.rs` documents `Def` as
     `let [rec] [async] binding {and binding}`, but `definition()` closed
     `Def` before parsing the `and …` tail, so `and is_odd n = …` became a
     top-level sibling Binding. The `close()` now runs after the tail,
     giving `Def > {first binding + Binding(and …)}`. Note: the *first*
     binding's name/params/body sit directly in `Def` (pre-existing shape,
     verified in earlier sections); only the `and` tails get the `Binding`
     wrapper, per `definition_tail`.
  Everything else in the section already parsed correctly, verified via
  `dump_trees` (fixture added there permanently): the four `for` and two
  `while` loops with indented body `Block`s (incl. `move orders`,
  `&mut cart.items`, TuplePattern), `par for` as one ForStmt with the `par`
  token inside, `struct Countdown`, `impl Iterator for Countdown` with
  `TypeAlias` + `Def`, `let rec sum_to`/`let rec drain` Defs, the
  `.filter/.map/.sum` chain with `fun` Closures, `fun (name, _)` params,
  `move fun event ->` indented-block closures (outer wrapper `Closure` >
  inner `Closure`, pre-existing design in `atom`), and the `function` closure
  with two `Arm`s. Suite stays 42/42. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 13 — the section after "## Loops, Recursion and
  Closures" in `syntax-sketch.md`: "## Local Functions and Tail Calls"
  (check where it ends and what `text` blocks it has; it may be short).

- Task 8, section 11 done: "## Collections and Strings" fixture
  `tests/fixtures/collections-and-strings.nz` (all four `text` blocks; the
  `orders.map(fun o -> o.total())  // error[unused-iterator]` line and the
  `let wrong = totals[customer]  // error: …` line skipped). Lossless and
  error-free immediately; the tree was structurally correct everywhere
  except one fix:
  **Index contents were flat tokens.** `totals[order.customer]` put the key
  in as raw tokens (`order`, `.`, `customer`) instead of `Path > Member`.
  `parser.rs`'s `postfix` LBracket arm now runs `self.expression(0)` for the
  key (D91/D267), keeping the flat take loop as a fallback for leftover
  tokens (commas, soup). `Index` is now `Index > Path > Member`, and
  `AssignStmt` follows it correctly inside the `for` body `Block`.
  Everything else verified via `dump_trees` (fixture added there
  permanently): TypeAnnot > Generics for `Vector<Job>` /
  `Map<SessionId, Session, SipHash>` (three type args fine), empty `[]`
  and `[small, large]` as Array, juxtaposed `Vector::from [small, large]`
  as Path + Arg, `List::new ()` / `Map::new ()` as Path > Arg > Parens,
  `.map(…).sum()` and `.lower()` as chained Members, `top_by(3, fun c -> …)`
  with two args, `sort_with(fun a b -> …)` with a two-Param Closure, the
  `for (word, n) in counts.top(10)` ForStmt with TuplePattern and indented
  body Block, and expression-statement calls (`orders.sort_by(…)`).
  Suite stays 42/42. Standing note: pre-existing dead-code warnings for
  `CALL`/`PREFIX`.
  Next: task 8, section 12 — "## Loops, Recursion and Closures" (lines
  1145–1303 of `syntax-sketch.md`): fixture
  `loops-recursion-and-closures.nz`, skip `// error` lines and non-Nozomi
  blocks.

- Task 8, section 10 done: "## Matching" fixture
  `tests/fixtures/matching.nz` (all six `text` blocks; the
  `let state = .Queued // error: …` line skipped). Two parser fixes, both
  the same bug class — **`{ … }` was not handled after a `.Variant`**:
  1. **Record pattern** `| .Rect { width, height, .. } -> …`: `pattern()`'s
     Dot branch consumed `.Rect` and stopped at `{`, so the arm reported
     "expected `->`". Now, after `.Ident`, a `{` opens a `RecordPattern`
     that consumes tokens to the `}` (D182 named fields; no substructure
     inside, matching how the bracket patterns already work).
  2. **Struct literal** `let tile = .Rect { x: 0.0, … }`: only `atom`'s
     name branch triggered `struct_literal`, so `.Rect { … }` left `{ x`
     as a stray Block. `atom`'s Dot branch now calls `struct_literal`
     when `{` follows (same `!touches_prev()` guard as the name branch),
     giving `Path > Variant` + sibling `StructLit > Field`s.
  Everything else in the section already parsed correctly, verified via
  `dump_trees` (fixture added there permanently): `Def > DefBody > Block >
  MatchExpr > Arm` with multi-line arm bodies in a `Block`, `Prefix` for
  `match &mut self.status`, `AssignStmt` for `attempts += 1`, `TuplePattern`
  with `RecordPattern`/`OrPattern`/`Guard`/`AsPattern` for the
  shipping_cost arms (`[_, ..] as all`), `IfStmt > Pattern` for `if let`,
  and `LetStmt` pattern + `Jump` for `let … else return None`. One quirk:
  an arm body can contain an empty `Path` node (e.g. `Path 549..549`
  before the `AssignStmt` of `attempts += 1`) — a pre-existing recovery
  artifact, harmless. Suite stays 42/42.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 11 — "## Collections and Strings" (lines 1078–1144
  of `syntax-sketch.md`): fixture `collections-and-strings.nz`, skip
  `// error` lines and non-Nozomi blocks.

- Task 8, section 9 done: "## Errors and Control Flow" fixture
  `tests/fixtures/errors-and-control-flow.nz` (all five `text` blocks;
  the `let eager = …` line with its `// error:` comment and help line
  skipped). Passed lossless/no-error immediately. One parser fix:
  **`binding`'s `=` body ignored D204.** `let fee =` followed by an
  indented block produced `LetStmt` with an empty value and the `Block`
  as a *sibling*; `binding` now uses `block_or_body()` for the body
  (definitions already did), giving `LetStmt > Block > IfStmt`. Every
  other construct in the section was structurally correct with no
  fixes: enums with `from` variants, `?`-labelled `Question > Variant`
  (D259), `Ok Config { port }` juxtaposed call with `StructLit`, inline
  `if … then … else …`, indented `if/else` branches, one-line `if verbose
  then …` (D263), statement `if` with indented body, `.expect(…)`, `*%`
  as one lexer token, `Unsafe`, `Closure` in `unwrap_or_else`. Fixture
  added to `dump_trees` permanently. Suite stays 42/42.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 10 — "## Matching" (lines 989–1078 of
  `syntax-sketch.md`): fixture `matching.nz`, skip `// error` lines and
  non-Nozomi blocks.

- Task 8, section 8 done: "## Ownership and Borrowing" fixture
  `tests/fixtures/ownership-and-borrowing.nz` (all eleven `text` blocks,
  the two `// error` lines skipped). Two fixes, one per cause:
  1. **Field views (D85/D213).** `val note : &mut self { log } -> …` left
     `{ log }` as a stray block and the `->`s as "expected a statement"
     errors. New `NodeKind::FieldView` in `tree.rs`; `parser.rs::type_inner`'s
     name branch now takes `{ … }` as a FieldView when the previous token is
     the ident `self`. The guard keeps `{` after other types out.
  2. **Layout: `>` closing generics counted as a binary operator.**
     `ends_with_binop` in `layout.rs` listed `Punct::Gt`, so
     `struct Parser<'src>` looked like a header ending in a binop: the
     first field line continued the header (no INDENT) and `pos: usize`
     became a stray Block at File level. `ends_with_binop` now takes the
     whole line and returns false for a trailing `<`/`>` when the line's
     angles balance (generics); `opens_block` and `boundary` pass token
     slices now.
  Also a latent parser bug fixed: `TypeOptional` (`T?`) opened *after*
  taking the `?`, so the node had an empty range and the token sat outside.
  Now the open wraps the token. Verified via `dump_trees` (fixture added
  there permanently): StructItem > Block > Field for both structs, Attribute
  for `#[linear]`, Receiver, InBody for `let … in`, the closure of
  `db.transaction(fun tx -> …)?` with the outer `?` wrapping the whole call
  (D208), and `...` as one node (section 6's fix). Suite stays 42/42.
  Standing note: pre-existing dead-code warnings for `CALL`/`PREFIX`.
  Next: task 8, section 9 — "## Errors and Control Flow" (lines 871–988 of
  `syntax-sketch.md`): fixture `errors-and-control-flow.nz`, skip
  `// error` lines and non-Nozomi blocks.

- Task 8, section 7 done: "## Blocks, Expressions and `in`" fixture
  `tests/fixtures/blocks-expressions-and-in.nz` (both `text` blocks, no
  `// error` lines). Passed lossless/no-error immediately and the tree was
  structurally correct with **no parser fixes**: the `~port:6543`
  continuation line becomes an extra nested `Arg` of the `connect` call,
  the `match` arms sit in the `MatchExpr`'s `Block` under the
  `let ok = i >= s.len() || match … with` line, and the two-line `while`
  header (ending in `&&`) is one `WhileStmt` whose deeper `process
  queue.pop()` line is the body `Block` (D204/D205 honoured). Fixture
  added to `dump_trees` permanently; suite stays 42/42. Standing note:
  `postfix` wraps every atom in a `Path` node, so a number, string, `if`
  or `match` appears as `Path > <kind>` — pre-existing, consistent across
  all fixtures. Next: task 8, section 8 — "## Ownership and Borrowing"
  (lines 687–871 of `syntax-sketch.md`): fixture
  `ownership-and-borrowing.nz`, skip `// error` lines and non-Nozomi blocks.

- Task 8, section 6 done: "## Definitions" fixture
  `tests/fixtures/definitions.nz` (four of five `text` blocks; the
  `let finish_all orders = …` line + help line skipped — body is a bare
  `…` placeholder). One parser fix: **`...` (three touching dots) parsed as
  an empty Variant plus two stray dot-only Member nodes.** `atom`'s Dot arm
  now consumes `...` as one node (Variant) when the next two tokens are
  also dots; `at_next_punct` does the lookahead. DESIGN-Q left in
  `parser.rs` and added under Open Questions. Everything else in the
  section already parsed correctly, verified via `dump_trees` (fixture
  added there permanently): `impl Cart`/`impl Order` → ImplItem with Defs,
  Receiver for `&self`/`&mut self`, LabeledParam for `~port` and
  `~(workers = 4)`, Params for `(mut order)`, TypeAnnot for `: Money`,
  Generics for `<T: Shape>`, Closure for `fun item -> …`, and the
  comment-only deeper lines under `let add_tax` stay trivia (layout is
  fine). Suite stays 42/42. Standing note: pre-existing dead-code warnings
  for `CALL`/`PREFIX` in `parser.rs`.
  Next: task 8, section 7 — "## Blocks, Expressions and `in`" (starts after
  "## Definitions", around line 620 of `syntax-sketch.md`): fixture
  `blocks-expressions-and-in.nz`, skip `// error` lines and non-Nozomi blocks.

- Task 8, section 5 done: "## Calls" fixture `tests/fixtures/calls.nz`
  (all six `text` blocks; the two `// error` lines skipped). Lossless and
  error-free immediately, but the tree was structurally wrong in two
  places; both fixed in `parser.rs`:
  1. **A trailing `?` (or `.await`) belonged to the last argument** instead
     of the whole juxtaposed call (D170: `(load_order 42)?`). New field
     `question_guard: u32`: raised around a juxtaposed argument's `unary()`
     in `call`'s arg loop and around `await`/`unsafe`'s inner `call()` in
     `atom`; the `?` loop and the `.await` suffix check skip while it is
     non-zero; and `expression()` saves/resets/restores it, so every fresh
     expression context (parens, arrays, tuples, struct fields, blocks,
     closure bodies) re-claims its own `?`. Result: `load_order 42?` →
     Path+Arg+Question, `await http::get url?` → Path>Await+Question, and
     in `fs::read (path_for user?)?` the inner `?` attaches inside the
     parens (sibling of Arg) while the outer `?` wraps the whole call.
     Pre-existing `?`-label behaviour (D259 `? "ctx"`, `? .Variant`) is
     untouched and still works.
  2. **A touching `(` after a name was a stray expression** — `log("hi")`
     parsed as Path(log) followed by a separate Parens at statement level.
     `postfix` now has a `Some(Punct::LParen) if touches_prev()` arm that
     opens an `Arg` and runs `paren_args`, giving `log("hi")` the same
     shape as a method call's argument list (`Arg > [ (, Arg, ) ]`).
  Fixture source added to `parser::tests::dump_trees` permanently. Suite
  stays 42/42. Standing note: pre-existing warnings for dead `CALL`/`PREFIX`
  constants and an unused `nozomi_syntax` dependency in `crates/nozomi`.
  Next: task 8, section 6 — "## Definitions" (starts at line 498 of
  `syntax-sketch.md`): fixture `definitions.nz`, skip `// error` lines and
  non-Nozomi blocks.

- Task 8, section 4 done: "## Variables and Literals" fixture
  `tests/fixtures/variables-and-literals.nz` (all five `text` blocks;
  `// error` lines skipped). Passed lossless/no-error immediately, but the
  tree was structurally wrong on `let byte = u8::try_from big ? .TooBig`:
  the `.TooBig` label landed in a stray juxtaposed `Arg`. Fix: the `?`
  loop in `parser.rs::call` now takes a `.Ident` into the Question node as
  a `Variant` (D259 `? .Variant payload`; this was the noted missing piece
  from section 1). Everything else in the section already parsed
  correctly: byte strings `b"PNG"` are one lexer token, char literals are
  single tokens, `f64::from count / 2.0` is a juxtaposed-Arg call plus a
  BinOp (D210 honoured), `shift x (-1)` is Prefix inside Parens, and
  `log::debug "…"` / `print "…"` parse as Path + Arg. The fixture source
  was added to `parser::tests::dump_trees` permanently. Suite stays
  42/42. Next: task 8, section 5 — "## Calls" (starts at line 398 of
  `syntax-sketch.md`): fixture `calls.nz`, skip `// error` lines and
  non-Nozomi blocks.

- Task 7b done: `layout.rs::reindent` now emits NEWLINE unconditionally
  before any DEDENTs; the DESIGN-Q comment is gone (the owner already
  decided the question — it's under "Decided" at the bottom).
  `nested_blocks` is the only test that needed a new expectation (its
  col-4 DEDENT onto an intermediate block now has a preceding NL);
  `else_lines_up_with_if` was unchanged — all its DEDENTs land on the
  bottom level, where NEWLINE was already emitted. The parser needed no
  logic change: `statements` already consumed a block's own DEDENT (the
  extra takes were removed in task 8 section 2), so the single shape
  NL* DED just works. Simplification done: deleted the dead
  `take_event_kind` helper and documented the one shape in
  `statements`/`block`. Suite stays 42/42. Standing note: pre-existing
  dead-code warnings for `CALL`/`PREFIX` constants in `parser.rs`.
  Next: task 8, section 4 — "## Variables and Literals" (lines 313–397
  of `syntax-sketch.md`).

- Task 8, section 3 done: "## Data" fixture `tests/fixtures/data.nz` (all
  five `text` blocks; the `// error[use-after-move]` line skipped). Two
  parser fixes, both the same bug class — **a keyword compared as text**:
  1. `parser.rs::record_update_ahead` looked for an `Ident` named "with",
     but `with` is `Keyword::With`, so `{ order with … }` parsed as a
     StructLit instead of a RecordUpdate. Now checks `Keyword::With`.
  2. `parser.rs::type_inner`'s fallback checked `at_ident()` for
     "dyn"|"impl"|"distinct"|"function", but `distinct`/`function` are
     keywords — `type OrderId = distinct u64` split into two TypeAliases
     with an empty Type. Now also takes `Keyword::Distinct`/`Keyword::
     Function` (the ident check remains for "dyn"/"impl" — `impl` is
     also `Keyword::Impl` but no fixture needs it yet).
  Tree verified via `dump_trees` (fixture added there permanently):
  StructItems with Fields, ImplItem with three Defs each with a
  DefBody/Receiver for `&self`, EnumItems with EnumVariants, MatchExpr
  with three Arms, RecordUpdate for the record-update statement.
  Standing note: `Keyword::With`/`Distinct`/`Function`/`Impl` are
  keywords, not idents — grep for `next_text() ==` / `at_ident()`
  comparisons when a keyword construct fails. `take_event_kind` is now
  dead code (warning); can be deleted opportunistically.
  Next: task 8, section 4 — "## Variables and Literals" (lines 313–397
  of `syntax-sketch.md`): five `text` blocks; fixture
  `variables-and-literals.nz`, skip `// error` lines and non-Nozomi blocks.

- Task 8, section 2 done: "A First Look" fixture
  `tests/fixtures/a-first-look.nz` (both `text` blocks concatenated; the
  `// src/order.*` comments stay as trivia). It passed lossless/no-error
  immediately, but the tree was structurally wrong; two parser fixes:
  1. `parser.rs::labeled_param` swallowed the definition's `=` as a
     default (`~dry_run =` in `.nz`). A default only follows a `:` type
     in the `val` line (D216), so `=` is now taken only after the colon.
     Without this, `let ship_all` got no `DefBody` and its body became
     a stray sibling block.
  2. `parser.rs::block` and the stray-Indent branch of `statements`
     called `take_event_kind(Dedent)` after the block closed, but
     `statements` already consumed the block's own DEDENT (bump +
     break). The extra take ate the *next* block's DED, so nested
     boundaries shifted one level: `let is_empty` landed inside
     `describe`'s body and the top-level `let ship_all` inside the
     `impl`. Both takes removed; nested blocks now nest correctly.
     This supersedes the DESIGN-Q in `layout.rs::reindent`? No — that
     question (NEWLINE-before-DEDENT ordering) is untouched; layout was
     verified correct here (two consecutive DEDs for col6→col4→col2).
  The fixture source was also added to `parser::tests::dump_trees`
  permanently (precedent: task 6). Suite stays 42/42.
  Next: task 8, section 3 — "## Data" (lines 207–313 of
  `syntax-sketch.md`): five `text` blocks (enum/struct declarations,
  `impl` bodies, etc.); fixture `data.nz`, skip `// error` lines and
  non-Nozomi blocks.

- Task 8, section 1 done: renamed the task-7 fixture
  `shortest-real-program.nz` → `the-shortest-real-program.nz` (kebab-case
  section name) and added the section's second `text` block (the `?`-label
  snippet); the `console` block is not Nozomi and was skipped. It passed the
  lossless/no-error check immediately, but the tree was structurally wrong:
  `? "label"` put the label in a stray juxtaposed `Arg`. Fix in
  `parser.rs::call`'s `?` loop: a string literal right after `?` is taken
  into the `Question` node (D259: `x ? "context"`). Suite stays 42/42.
  Note: D259 also allows `? .Variant payload` labels (e.g. `? .Read`,
  D223); not handled yet — `// DESIGN-Q:` not needed, just missing. If a
  later section uses `? .Variant`, extend that loop. Also note a top-level
  bare `let` binding (no `val` line) parses fine as `LetStmt` at file top
  level — the section's snippet relies on that.
  Next: task 8, section 2 — "## A First Look" (lines ~105–206 of
  `syntax-sketch.md`): one `.nzi`-style block with `struct`/`enum`/`impl`/
  `val` lines and one `.nz` block with struct fields and bodies. Fixture
  name `a-first-look.nz`; skip `// error` lines and non-Nozomi blocks.

- Task 7 done: `crates/nozomi_syntax/tests/fixtures.rs` reads every `.nz` file
  in `tests/fixtures/` (via `CARGO_MANIFEST_DIR`, sorted), asserts no parse
  errors, `to_text() == source` and the root is a `File` node, and names the
  failing file in each assertion message. One fixture added:
  `tests/fixtures/shortest-real-program.nz` — the "## The Shortest Real
  Program" word-counter program from `syntax-sketch.md` (only the main
  `text` block, not the later `?`-label snippet; task 8 copies section blocks
  anyway). Filter caveat: `scripts/test.sh fixtures::` matches nothing — the
  integration test is named `doc_fixtures_parse_losslessly` with no module
  prefix — so run the full suite. Suite is now 42/42.
  Next: task 8 — pick the first not-yet-done section of `syntax-sketch.md`,
  copy its `text` blocks into `tests/fixtures/<section-name>.nz`, skip
  non-Nozomi blocks and `// error` lines, fix whatever fails. Naming decision
  for task 8: section files are kebab-case section names; this section would
  be `the-shortest-real-program.nz` if task 8 redoes it, but the fixture
  already exists — reuse or rename rather than duplicate.

- Task 6 done: `tests::word_counter` already passed the lossless/no-error check
  after task 5 (it was part of the 41/41 run), so the work was verifying the
  tree is *structurally* real, not just byte-exact. Dumped it (added the
  fixture to `parser::tests::dump_trees`): File → Def (DefName, Params,
  DefBody → Block → LetStmt, ForStmt with TuplePattern and an indented body
  Block, `Ok ()` call). All sound. Added a `has_kind` helper and structural
  assertions (File, Def, LetStmt, ForStmt, TuplePattern) to the fixture so it
  checks shape, not only reconstruction. Suite stays 41/41. One observation
  for task 8: string literals are single tokens (the lexer tracks `#{…}`
  interpolation) and the parser wraps them in a `Path` node — there is no
  StringLit `NodeKind`, so fixtures with strings parse fine but lose the
  interpolation structure until later increments.
  Next: task 7 — `tests/fixtures.rs` parsing every `.nz` file plus the
  "## The Shortest Real Program" fixture.

- Task 1 done: `Builder::finish` had two bugs, not one. The `else if`
  branch overwrote the root's children with a fresh range (dropping the
  real children) *and* included the root's own id. Fix: `taken.split_off(1)`
  drops the root id (it is always the first buffer entry after all frames
  close, since `flush_trivia` runs first in `finish` and appends after it),
  then the trivia is appended to the root's existing children range.
  `scripts/test.sh tree::` passes (3/3); full suite now 18 pass / 19 fail,
  with `parser::tests::broken_input_is_kept_not_dropped` still overflowing
  the stack (task 2).
- Task 2 done: three non-progress bugs, all in `parser.rs`.
  1. `starts_argument` returned `true` unconditionally when no token had
     been consumed yet, so a file starting with a non-atom (e.g. `=`)
     looped `call → Arg → unary → call` forever (the stack overflow).
     Now the kind check alone decides when there is no previous token.
  2. `atom` did not consume `true`/`false` (they are `Keyword::True` /
     `Keyword::False`, not literals), while `starts_argument` claimed them
     as arguments — `then true` recursed forever. `atom` now takes them.
  3. Every `while … { expression / pattern / type_inner }` loop needed a
     progress guard (break when the body consumes nothing): tuple, array,
     struct-literal (both copies), `paren_args`, tuple pattern, type chain,
     type tuple. Without it, round 0 of `random_token_soup_never_panics`
     (`{ :: …`) ate 2 GB opening empty Path nodes.
  Full suite now finishes with no TIMED OUT / KILLED / STACK OVERFLOW:
  19 pass / 21 fail. `random_token_soup_never_panics` passes; its round-99
  input `"&& ] { \nlet | ) in ) in while | : \n+ { ~ val ~ \ny "` is no
  longer lossless — a real failure for task 5, not a hang.
  Debugging tip: `dbg!` output is lost when a test aborts; run the test
  binary directly (`target/debug/build/nozomi_syntax/*/out/nozomi_syntax-*`,
  skipping `.rcgu.o` files) with `--nocapture`, or write progress to a file
  from inside the test.
- Task 3 done: all three lexer fixes are in `lexer.rs`.
  1. `lex_quote`: the escape branch consumed only the backslash, so
     `'\n'` lexed as lifetime `'\n` plus a stray `'`. It now consumes the
     backslash and the whole escaped character (`next_char`).
  2. `spacing_and_touching`: the test asserted `f` and `x` touch in
     `"f x.len()"`, but a space is a gap (D169). The assertion is now
     `!touching`; the second assertion (`.len` touches `x`) still holds.
  3. `comments_are_trivia`: a comment's trivia span now absorbs its
     terminating newline when the next line is another comment, so a
     comment block tiles as one span per line; the last comment before
     code leaves its newline to the whitespace run. That is the only
     tiling giving 3 spans with `trivia[1]` a DocComment.
  Also: `literals` expected 7 tokens from a source with 6 literals; the
  count is now 6 (D190: one char literal is one token). Full suite is
  22 pass / 18 fail, no TIMED OUT / KILLED / STACK OVERFLOW. Next: task
  4 (layout) — the failing layout tests show `NL`/`DED` order problems.
- Task 5 done: all 8 failing parser tests pass; full suite 41/41. Six causes,
  all in `crates/nozomi_syntax/src/parser.rs`:
  1. **Double takes.** `take_punct` / `take_kw` already consume the token, but
     seven sites called `self.take()` again right after (the `=` of a binding,
     definition and definition tail, an `if let … =`, the `in` and `else` of a
     binding, both `when`/`if` guards, and the `:` of a type annotation).
     That silently ate the *first token of the body*, which is why
     `let packed = (mode << 4) || low` lost its `(` and `let label = if …`
     lost its `if`. Removing the extra takes fixed most failures at once.
  2. **`if` and `match` were not atoms.** D49/D174 make `if` a value, so
     `atom` now routes `Keyword::If` to `if_statement` and `Keyword::Match` to
     `match_expression`; `if_statement` uses `block_or_body()` for both
     branches, so `if c then a else b` parses without an indented block
     (D200) while indented branches still work.
  3. **`|` was ambiguous.** `||` and `|` are the same `Punct::Pipe`, and
     `in_arm()` was a stub returning `false`. New field `arm_depth`, raised
     around an arm's body, makes `binop_prec` skip `Pipe` there (D141) so the
     body stops and the next `|` starts the next arm; `in_arm` now reports it.
     `declaration` also gained an `enum_body` flag so `| Variant` lines are
     `EnumVariant`s, not arms.
  4. **Paths stopped at `::`.** `atom`'s name fallback now consumes
     `ident (:: ident)*`, so `fs::read`, `Map::new` and `std::f32::PI` are one
     `Path` node instead of a path plus leaked segments.
  5. **Missing constructs:** `field_ahead`/`field` for `id: u64` in a struct
     and `name: value` in a struct literal, `enum_variant` for `| Shipped Time`
     (D182), and `channel_ahead` so a `select` arm's `| job <- jobs.recv() ->`
     parses (`<-` is two tokens, D291).
  6. **`let` never saw its own name.** `let_statement`'s scan started *at* the
     `let` and broke on the first token, so `definition` was always false and
     `let rec is_even n = …` parsed as a binding. The scan now starts at
     `self.pos + 1`.
  Also: `record_update_ahead` and `tuple_ahead` decremented their bracket
  level below zero on unbalanced soup (`[ ] ]`), which panicked with
  "attempt to subtract with overflow"; both use `saturating_sub` now.
  `mod tests` keeps a `dump_trees` test that prints tree shapes — useful when
  debugging the parser, and it asserts losslessness too.
  Next: task 6 — `tests::word_counter` in `lib.rs` is the first end-to-end
  fixture; it has never run against a real tree.
- Task 4 done: all fixes in `crates/nozomi_syntax/src/layout.rs`.
  1. **EOF order (shared cause):** `run()` emitted DEDENTs and *then* a
     trailing NEWLINE. Now: when blocks were open at EOF, the DEDENTs are
     the last events and no trailing NEWLINE is added (`blocks_close_at_eof`
     wants `DED` last).
  2. **`starts_chain`/`starts_standalone`** used `token.range.end` (a byte
     offset) as an index into the token array; now they use `line.first + 1`
     plus an adjacency check. That is why `.map(g)` broke the chain.
  3. **`inconsistent_indent_is_an_error`:** the error branch was dead code
     (the while-loop pops until `line.indent >= top`). `reindent` now takes
     an `opens` flag: a non-opener line that lands *above* every open block
     is the error; an opener line INDENTs there.
  4. **`header_pending`:** a header line ending with a binary operator
     (`for x in a +`) continues into the next deeper line; the line after
     that starts the body, so it emits `NL INDENT` (D204: the loop header
     is one logical line). New flag `header_pending` on `Layout`.
  5. **NEWLINE-before-DEDENT rule:** `else_lines_up_with_if` expects `NL
     DED` but `nested_blocks` expects bare `DED`. The only split consistent
     with all tests: a NEWLINE precedes a DEDENT that lands on the bottom
     level (or when no DEDENT is emitted); a DEDENT onto an *intermediate*
     open block is itself the boundary. The docs have no event trace for
     this — `// DESIGN-Q:` comment in `reindent`.
  6. **Two test expectations were miscounts** (changed, per rule 4): the
     chain source has 14 tokens (4 + `.filter(f)` 5 + `.map(g)` 5), and
     each match arm is 4 tokens (`| A -> 1`), so `match_arms` is 3+4+4.
     D204 plus losslessness make the old counts (10 and 9) impossible.
  Full suite now 31 pass / 9 fail (the 9 are parser/lib tests, tasks 5–6),
  no TIMED OUT / KILLED / STACK OVERFLOW. Next: task 5 — list parser
  failures with `scripts/test.sh parser::` and fix one per session.

- Session 66 was interrupted mid-way through task 15; its unfinished
  formatter work is in stash@{0} ("interrupted session 66"). It broke 1
  test when stopped. **Consumed by session 13**: its two files
  (`format.rs`, `doc-decisions.nz`) were taken with
  `git checkout 'stash@{0}' -- …`; the old AGENTS.md and script in the
  stash stay out (the committed versions are newer).
