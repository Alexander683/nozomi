# Tasks

Take the first unchecked task. Do only that one (see AGENTS.md). What was done
before is in the git history: `git log -p TODO.md`.

State on 2026-12-24: `nozomi run` interprets a program and `nozomi build`
compiles it through Rust (D341). Programs can have several files and `.nzi`
interfaces, `par for` uses real threads, `Atomic<T>`, `Set`, `Map`, `Heap`,
`Deque`, `Json`, `Math`, `Random` and `Block` work, and the standard library is
being written in Nozomi, in `std/`. The owner allowed Claude to write it, which
relaxes rule 12 of AGENTS.md for work they ask for. Comments in `std/` say only
what the name and the code don't.

- [ ] **29. `Vector` in Nozomi.** `std/core/vector.nz` on `Block`, used by
  `nozomi build` the way it uses `std/core/map.nz` (`core_map` in `lower.rs`,
  `map_glue` in `rust.rs`). `tests/native/stack.nz` is a first version. Left:
  literals, patterns, slices, loops, `par for` and the `items_` functions, which
  all expect Rust's `Vec`. Done when `runtime.rs` has no `Vec` stand-in, the
  tests pass, and a push/read loop is no slower than before.
- [ ] **30. `String` in Nozomi**, on `Vector<u8>`, in the same way.
- [ ] **31. Rust crates.** `use Rust.…` (D308, `../docs/design/interop.md`).
- [ ] **19. Block comments.** `/* … */` (D52) isn't lexed: the compiler reports a
  syntax error and `nozomi fmt` writes `/ * … * /`. Make it trivia in `lexer.rs`.
- [ ] **20. `match & x` formats to `match  x`**, with two spaces
  (`match_borrow_removal` in `format/calls.rs`).
- [ ] **27. `nozomi fmt` rewrites old spellings**, one pass each in `PASSES`:
  `a::b` → `a.b` (D308); `x.m(a, b)` → `x.m a b` and `x.m()` → `x.m` (D309,
  D310); `for x in &mut xs` → `for mut x in xs` (D312); `return Err e` →
  `fail e` (D313); `#[derive(…)]` → `deriving` (D314); a needless last `Ok ()`
  (D318).
- [ ] **32. `nozomi check` finds every error** that `nozomi build` would: types
  and ownership too, so a program that passes also builds. Today it reports only
  syntax errors, and ownership errors come from `rustc`. Read D341.
- [ ] **33. Errors for tools.** `nozomi check --json` gives each error with its
  code, place and exact fix. `nozomi fix` applies the fixes, and `nozomi explain
  <code>` explains one; both are in `../docs/design/toolchain.md`, and errors
  already mention the second.
- [ ] **34. A short language guide for AI**, as a skill: the syntax, the library
  and the mistakes a Rust or OCaml habit leads to. Its examples run as tests.
- [ ] **35. Show the inferred types**: a command that prints a program with the
  type of every function, parameter and `let`.
- [ ] **36. A benchmark for AI.** 30 small tasks in Nozomi, Rust, Go and Python:
  how many are solved, in how many attempts and tokens. It needs 32 to 34 first.

## Known Gaps

The language:

- `async` and tasks don't exist. Lifetimes, `async` and field views are refused
  in a `val` line. `nozomi interface` and `nozomi explain` don't exist, though
  errors mention the second.
- `package val` counts as public, because there is only one package.
- A `match` arm can't hold a `return` in the type checker.
- A type of the program's own can't be called `List` or `Box`.
- Supertraits, associated types and `dyn` aren't checked.

`nozomi run`:

- It doesn't check ownership, so it accepts programs that `build` refuses, and
  after `let b = a` it shares the value instead of moving it.
- `par for` runs one item at a time, and a race that goes through a function
  isn't seen.
- No `Ptr.from_mut`, `Ptr.from_ref`, `impl Drop`, or functions that return
  `&mut` to a number, a variant or a tuple. `u64` stops at 2^63 - 1.

`nozomi build`:

- It needs `rustc`. What it can't do yet is reported as `unsupported`.
- No `par for` over a user's own iterator, and no shared pool of threads (D100,
  D292): each loop starts its own.

`nozomi fmt`:

- On broken code, formatting twice can differ from formatting once
  (`cargo run --release --example fuzz -- 1 100000` finds cases).

## Open Questions

Design questions the docs didn't answer, for the owner. Most have a
`DESIGN-Q` comment in the code.

The language:

- **`main` with a list.** `let main (paths: Vector<String>) = …` takes every
  argument that is left. D317 doesn't mention it (`eval.rs`).
- **A module named like its type.** `Set` means the type `Nozomi.Set.Set`. The
  library does this for `Set`, `Heap` and `Deque`; should a program's own
  modules (`link.rs`)?
- **`take` and `skip` on a Vector variable.** The docs have them on iterators
  only. For elements that aren't `Copy`, `build` lets them consume the Vector
  (`lower.rs`).
- **Ranges.** The docs use `a..b` and `a..=b` but don't define them (`ast.rs`).
- **Format specs.** `#{n:05}` and `#{n:x}` work, but D315 doesn't list them, and
  `#{-5:05}` prints `000-5`.
- **`Display`.** The docs don't name its method; it is `fmt` now. `#{x}` on a
  value without `Display` prints its debug form.
- **`Debug`.** `#{x:?}` works on every type. Must it be derived?
- **Floats.** `<` works on them, though `sort` and `max` refuse them.
  `let x = 0.5` is an `f64` when nothing else decides, unlike integers (D24).
- **`for _ in 0..10`** is `annotation-needed`, since integers have no default type.
- **`nozomi check`** reports only syntax errors; `toolchain.md` puts type errors
  there too. They come from `nozomi types`, `run` and `build`.
- **Names.** `next` may name a function. May other keywords?

The formatter, which can't see types:

- Does `x.clone()` on a field or a call that gives an `Rc` become `.share()`?
- Does `y.into()` change when its target isn't on the binding?
- Does `Box::new` around something else stay in a file with a recursive enum?
- Does `std::Option<User>` become `std::User?`?
- Do `move fun` and `async fun` closures become `function`, and does
  `fun a b -> b - a` change?
- Does writing through a raw pointer keep its `*` (D276)?
- Which blank lines are wanted? Now: never two in a row, none at the end.
- Does a trailing comment count toward the 80 columns (D307)?
- May `a+b` stay as it is (D210)? It becomes `a + b`.
- Is a region of `let … in` that runs to the end of its block dedented (D203)?

## Notes From Past Sessions

- One parser serves both the compiler and the formatter:
  `crates/nozomi_syntax/src/parser/`. A rule wraps what it reads in
  `node(kind, …)`, and that builds the formatter's tree.
- `scripts/test.sh` writes `target/last-test-run.txt`, so don't run two at once.
