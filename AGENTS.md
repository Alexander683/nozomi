# Azra

Azra is a new programming language. This repo is its front end in Rust.
The design is already done and written down; your job is to implement it,
not to redesign it.

## Where Things Are

- `crates/azra_syntax/src/`: the pipeline, in this order:
  `lexer.rs` → `layout.rs` (indentation becomes blocks) → `parser.rs`,
  which builds `tree.rs` (a lossless syntax tree: it keeps every byte of the
  source, so `tree.to_text() == source` always). `lib.rs` wires them together.
- `crates/azra/`: the `azra` command-line tool. Empty for now.
- `../docs/design/`: the design. The files are long, so never read one whole:
  `grep -n` for what you need, then read that range.
  - `decisions.md`: every decision, numbered D1–D307. `grep -n "| D204 "`
    finds one.
  - `syntax-sketch.md`: the grammar, by example. The layout rule is in the
    section "### The Layout Rule".
- `TODO.md`: the task list. **Read it at the start of every session.**

## Running Tests

Always use the script. **Never run `cargo test` or `cargo run` directly.**

```sh
scripts/test.sh                       # everything
scripts/test.sh lexer::               # tests whose name contains `lexer::`
scripts/test.sh -- --skip tree::      # skip some
scripts/test.sh -- --exact parser::tests::control_flow   # just one
```

The script kills any test that runs past 60 seconds or uses more than 2 GB of
memory. A test once looped and took 347 GB of memory, which froze the
computer. If the script says TIMED OUT, KILLED or STACK OVERFLOW, there is
an infinite loop or endless recursion. Find it by **reading the code**, and
don't re-run the same test hoping for a different result.

The last run's full output is in `target/last-test-run.txt`; the last build's
is in `target/last-build.txt`.

## Rules

1. **One task per session.** Take the first unchecked task (`- [ ]`) in
   `TODO.md`, do only that, then stop and report. Don't start the next one.
   `- [!]` means a task was skipped after several failed sessions; leave it.
2. **Before you commit,** run `scripts/test.sh`. Never commit code that
   doesn't compile. Never commit a change that makes a passing test fail.
3. **Commit messages state facts:** what changed and the test count, for
   example `lexer: lex char literals (passing: 15/40)`. Don't write "with
   tests" or "works" unless the script says so.
4. **Don't weaken tests to make them pass.** Change a test's expected value
   only if the design docs show the test is wrong, and name the D-number in
   the commit message.
5. **Don't redesign.** If the docs answer a question, follow them. If they
   don't, choose the simplest option, leave a `// DESIGN-Q: <question>`
   comment, add the question under "Open Questions" in `TODO.md` and move
   on. Don't spend more than a few paragraphs of thinking on one question.
6. **Don't loop in your head.** If you notice you are re-checking the same
   reasoning, stop and run a test or add a `dbg!` instead. Evidence beats
   more thinking.
7. **Read narrowly.** Files are long. Use `grep -n` to find a function, then
   read only that range.
8. **Finish by updating `TODO.md`:** check off the task, and add one or two
   lines on what you found that the next session needs to know.
