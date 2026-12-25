# For AI Agents

Read `CONTRIBUTING.md` for the rules and `ARCHITECTURE.md` for where things are.
`nozomi guide` teaches the language: read it before you write any `.nz` file.

- Do one thing for each pull request, and start with a test that fails.
- Run `cargo test` before you commit. Never weaken a test to make it pass.
- `nozomi run` and `nozomi build` must do the same.
- Add no crates to the compiler.
- Ask in an issue before you change syntax or anything a user would notice.
- If a test never ends or uses a lot of memory, stop it and read the code.
- Report what you ran and what failed. A person reads, tests and can explain
  the change before it is sent.
