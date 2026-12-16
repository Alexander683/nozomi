# Nozomi

Nozomi is a new programming language. This repo is its front end in Rust.
The design is already done and written down; your job is to implement it,
not to redesign it.

## Where Things Are

- `crates/nozomi_syntax/src/`: the pipeline, in this order:
  `lexer.rs` → `layout.rs` (indentation becomes blocks) → `parser.rs`,
  which builds `tree.rs` (a lossless syntax tree: it keeps every byte of the
  source, so `tree.to_text() == source` always). `lib.rs` wires them together.
- `crates/nozomi/`: the `nozomi` command-line tool. Empty for now.
- `../docs/design/`: the design. The files are long, so never read one whole:
  `grep -n` for what you need, then read that range.
  - `decisions.md`: every decision, numbered D1–D307. `grep -n "| D204 "`
    finds one.
  - `syntax-sketch.md`: the grammar, by example. The layout rule is in the
    section "### The Layout Rule".
- `TODO.md`: the task list. **Read it at the start of every session.**

## Running Tests

Always use the script. **Never run `cargo test` or `cargo run` directly.**
The one exception is the benchmark command in TODO.md task 13, which has its
own `timeout`.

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
9. **Commit and push often.** Commit every time something new works (a
   test that failed now passes, a fixture is done, a bug is fixed), not
   once at the end, so a crash never loses more than a little work. After
   each commit, run `git push`. Never `git push --force`, never amend,
   rebase or reset commits that are already pushed. If a push fails (no
   network, for example), keep working and push again after the next
   commit.
10. **Found work becomes a task, not a detour.** If you notice a bug or a
    missing piece outside your task, don't fix it now. Add it to the end of
    the task list in `TODO.md` (at most 2 per session), in the format
    below, and carry on with your own task.

11. **`scripts/` and `AGENTS.md` belong to the owner.** Never edit,
    revert, stash or pop changes to them, even if `git status` shows them
    as leftovers: the overnight script may be running from that very file,
    and changing it under a running script breaks it. If one of them needs
    a change, describe it under "Open Questions" in `TODO.md`. A stash you
    didn't make: leave it alone unless `TODO.md` says what to take from it.
12. **The owner writes the standard library.** Don't write std code
    (`.nz` or `.nzi` for `Vector`, `String`, maps, iterators, formatting,
    I/O and so on), don't add std tasks, and don't edit a `std/` folder if
    one appears. When compiler work needs a std type, use the smallest
    stand-in inside the test itself and note under "Open Questions" in
    `TODO.md` what the std needs to provide.

## Planning Sessions

When a session is told to plan, `TODO.md` has no unchecked tasks left.
Don't write code in a planning session; only add tasks.

1. Read the milestone table in `../docs/design/roadmap.md` (`grep -n "| M0 "`).
   Work on the earliest milestone whose acceptance tests are not all met
   yet. If you believe one is fully met, write why under "Notes From Past
   Sessions" and move on to the next milestone.
2. Read the docs that milestone points to (for example "## Compiler
   Architecture" in `../docs/design/toolchain.md`), only the parts you need.
3. Add 3 to 6 tasks to `TODO.md`, numbered after the last one, in the order
   they should be done. Each task says:
   - what to build and which files to touch,
   - which doc sections and D-numbers to read first,
   - **how to tell it's done**, with a command, for example "`scripts/test.sh
     types::` passes" or "a fixture for every example in section X".
   A task must fit in one session. Bigger work is a repeating task: "one
   X per session; leave this unchecked until every X is done", like task 8.
4. Never add tasks that change the design or the docs, write the
   standard library (rule 12), need a new dependency, or only tidy code without bringing a milestone closer.
5. Update the "State on …" line at the top of `TODO.md`, then commit and
   push.

A task looks like this:

```markdown
- [ ] **14. Short title.** What to build, in which files. Read X and D123
  first. Done when `scripts/test.sh something::` passes.
```
