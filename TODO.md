# Tasks

Take the first unchecked task. Do only that one (see AGENTS.md).

State on 2026-12-12: it compiles; 12 of 40 tests pass. Every test that
builds a tree (tree, parser, lib) hangs or eats memory because of task 1, so
their real results are unknown until it is fixed.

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
- [ ] **5. Parser: the remaining failures,** one test per session. List
  them with `scripts/test.sh parser::`.
- [ ] **6. End to end: `tests::word_counter` in `lib.rs`.**
- [ ] **7. Set up doc fixtures.** Create `crates/azra_syntax/tests/fixtures.rs`:
  a test that parses every `.az` file in `crates/azra_syntax/tests/fixtures/`
  and checks, for each file, that there are no parse errors and that
  `tree.to_text()` equals the file. It must name the failing file. Add one
  fixture: the "## The Shortest Real Program" example from
  `../docs/design/syntax-sketch.md`.
- [ ] **8. Doc examples become fixtures, one section of
  `../docs/design/syntax-sketch.md` per session.** Copy the section's Azra
  code blocks (```` ```text ````) into
  `tests/fixtures/<section-name>.az`. Skip blocks that are not Azra (shell
  commands, compiler output) and lines marked `// error`, which show
  mistakes on purpose. Then fix the lexer, layout or parser until the
  fixture passes. When a section is done, add it to the list below and
  leave this task unchecked. Check it off only when every section is done.
  Sections done: (none yet)

## Open Questions

Design questions the docs didn't answer. Each has a `// DESIGN-Q:` comment
in the code. The project owner decides these.

- **Layout: when does a DEDENT need a preceding NEWLINE?** Current rule
  (task 4): a NEWLINE precedes a DEDENT that lands on the bottom level or
  when no DEDENT is emitted; a DEDENT onto an intermediate open block is
  itself the boundary. The docs have no event trace; `else_lines_up_with_if`
  and `nested_blocks` are the only evidence. `// DESIGN-Q:` in
  `layout.rs::reindent`.

## Notes From Past Sessions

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
  binary directly (`target/debug/build/azra_syntax/*/out/azra_syntax-*`,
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
- Task 4 done: all fixes in `crates/azra_syntax/src/layout.rs`.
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
