# Tasks

The tasks, known gaps and open questions are GitHub issues:

```sh
gh issue list --label next       # what comes first
gh issue list --label bug        # or feature, speed, decision
gh issue list --label "area: fmt"
gh issue view 4
```

`decision` marks a design question for the owner. New work and new questions
become issues too, not lines in this file. `Closes #4` in a pull request closes
the issue.

Nothing is marked `next`: the owner picks what comes after Rust crates.

## State

On 2026-12-24: `nozomi run` interprets a program and `nozomi build` compiles it
through Rust (D341). Programs can have several files and `.nzi` interfaces, and
`par for` uses real threads. Map, Vector and String are written in Nozomi, in
`std/core/`. Rust crates listed under `[rust]` in `package.toml` can be used
(`crates/nozomi_compiler/src/rust_crates/`); `run` builds programs that use
them. The owner allowed Claude to write the standard library, which
relaxes rule 12 of AGENTS.md for work they ask for. Comments in `std/` say only
what the name and the code don't.

## Notes From Past Sessions

- One parser serves both the compiler and the formatter:
  `crates/nozomi_syntax/src/parser/`. A rule wraps what it reads in
  `node(kind, …)`, and that builds the formatter's tree.
- `scripts/test.sh` writes `target/last-test-run.txt`, so don't run two at once.
- `nozomi bench --against <revision>` shows whether a change made programs
  slower. Run it for every change to `std/core/` or to the generated Rust.
