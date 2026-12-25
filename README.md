# Nozomi

A programming language that aims to run like Rust and read like OCaml and
Ruby.

```nozomi
/// Prints the most common words in a file.
let main path ~(top = 3) =
  let text = try Fs.read path else "reading #{path}"
  let mut counts: Map<String, u32> = Map.new
  for word in text.lower.words
    counts[word] += 1
  let mut pairs = Vector.new
  for (word, n) in move counts
    pairs.push (word, n)
  pairs.sort_by fun (_, n) -> u32.MAX - n
  for (word, n) in pairs.take top
    print "#{n:>5}  #{word}"
```

```sh
nozomi run wordcount.nz notes.txt               # run it like a script
nozomi build wordcount.nz && ./wordcount notes.txt   # or compile it
```

Nozomi (望み) is Japanese for "hope" or "wish".

> **Nozomi is young.** It is a personal project, the language still changes,
> and a lot is missing. See [what doesn't work yet](#what-doesnt-work-yet).

## What Makes It Special

### Loops and functions are equals

Write a loop when a loop is clearer, and a chain when a chain is. Neither is
the "proper" way.

```nozomi
let total_with_a_loop (orders: &[Order]) =
  let mut total = 0
  for order in orders
    continue if !(is_open order)
    total += order.total
  total

let total_with_a_chain (orders: &[Order]) =
  orders
    .filter is_open
    .map .total
    .sum
```

### No garbage collector, and little ceremony

Memory works as it does in Rust: every value has one owner, and is freed when
its owner goes away. Types are inferred, also for most parameters, and there
are no braces, semicolons or empty `()` after a call. When something is wrong,
the compiler points at both ends of the problem:

```text
error[use-after-move]: `name` was moved, so it can't be used here
  --> errors.nz:18:26
   |
17 |     match port name with
   |                ---- it was moved here
18 |       | Ok n -> print "#{name} is #{n}"
   |                          ^^^^
   |
   = help: copy it with `.clone` where it is moved, or borrow it instead
```

### Errors are values you can see

There are no exceptions. A function that can fail returns a `Result`, and
`try` marks every place where it can stop early.

```nozomi
let port name : Result<u32, ConfigError> =
  let text = try setting name else .Missing name
  let Ok n = text.parse else fail .NotANumber text
  fail .NotANumber text if n > 65535
  Ok n
```

### Threads without data races

Put `par` in front of a loop and it runs on every core.

```nozomi
let found: Atomic<u32> = Atomic.new 0
par for n in 0..limit
  if is_prime n then _ = found.fetch_add 1 .Relaxed
```

Forget the `Atomic`, and the program doesn't compile:

```text
error[data-race]: `found` is shared by every thread of this `par for`, so it can't be changed here
  |
4 |     found += n
  |     ^^^^^
  |
  = help: count in an `Atomic`, or change the item itself with `par for mut`
```

### `match` never forgets a case

Add a variant to an enum, and every `match` that doesn't handle it is an error:

```text
error[non-exhaustive]: this `match` doesn't cover every `Status`
  |
7 |   match status with
  |   ^^^^^^^^^^^^ not matched: `.Cancelled`
  |
  = help: add the missing arm, with a typed hole for its result: `| .Cancelled -> ???`
```

### Tests live next to the code

```nozomi
#[test]
let open_orders_only () =
  let orders = [order 1 .Pending, order 2 .Cancelled]
  assert count_open orders == 2
```

`nozomi test` finds and runs them, and a wrong `assert` shows both sides:

```text
`open_orders_only` failed, orders.nz:12:1
error: this isn't true
  left:  1
  right: 2
  --> orders.nz:15:10
   |
15 |   assert count_open orders == 2
   |          ^^^^^^^^^^^^^^^^^^^^^^
```

### Rust crates work

List a crate in `package.toml`, next to your program:

```toml
[package]
name = "ids"

[rust]
regex = "1"
```

Then use it as if it were written in Nozomi:

```nozomi
use Rust.regex.Regex

/// Finds every `id=…` in a text, with the `regex` crate.
let find_ids (text: &String) : Result<Vector<String>, Error> =
  let pattern = try Regex.new r"id=(\d+)"
  let mut ids = Vector.new
  for found in pattern.captures_iter text
    if let Some id = found.get 1 then ids.push id.as_str
  Ok ids
```

What goes under `[rust]` is what Cargo has under `[dependencies]`. A
`package.lock` keeps the versions. Types, borrows and errors are checked as in
the rest of the program. [Some things are missing](#what-doesnt-work-yet).

A Rust trait brings its methods to Nozomi's own types: after
`use Rust.rand.seq.SliceRandom`, a Vector can `cards.shuffle &mut rng`.

A struct or an enum gets a Rust derive by its path. Here is JSON, with
`serde = { version = "1", features = ["derive"] }` and `serde_json = "1"`:

```nozomi
use Rust.serde_json.from_str
use Rust.serde_json.to_string

struct User deriving Rust.serde.Serialize, Rust.serde.Deserialize
  name: String
  tags: Vector<String>
  boss: User?

let main () =
  let ada = User { name: "ada", tags: ["math"], boss: None }
  let bob = User { name: "bob", tags: [], boss: Some ada }
  let text = try to_string bob
  print text
  let back: User = try from_str text
  print back.boss.unwrap.name
```

It works with Nozomi's own String, Vector and Map: Rust gets a twin of the type,
with its own ones in it. The derived trait's functions are there too, so a struct
that derives `Rust.clap.Parser` can read the command line with `Args.parse`.

Rust's own library is there too, without a `package.toml`:

```nozomi
use Rust.std.thread.spawn

let main () =
  let names = ["ada", "bob"]
  let count = spawn move fun () -> names.len
  print "#{count.join |> .unwrap}"
```

### Nothing happens behind your back

- Whole numbers that overflow stop the program, in every build. To wrap
  around, write `+%`.
- Number types never convert silently.
- There is one way to write each thing, and `nozomi fmt` knows it.
- Raw memory needs `unsafe`, and `nozomi run` checks even that: it stops when a
  program reads memory nobody wrote to. `nozomi run --check-unsafe` finds far
  more mistakes, with [Miri](https://github.com/rust-lang/miri).

### The library is written in Nozomi

Even [`Vector`](std/core/vector.nz), [`String`](std/core/string.nz) and the
[hash map](std/core/map.nz). They are short, and meant to be read.

For scripts and command-line tools there are [`Fs`](std/fs.nzi), [`Path`](std/path.nzi),
[`Env`](std/env.nzi) and [`Process`](std/process.nzi), as in [`todos.nz`](examples/todos.nz).

## Install

Before the first tagged release is published, build from source with
[Rust](https://rustup.rs) 1.95 or newer:

```sh
cargo build --release
target/release/nozomi run examples/orders.nz
```

Once a release is published (and the repository is public), prebuilt binaries
for Linux and macOS can be installed without building from source:

```sh
curl -fsSL https://raw.githubusercontent.com/nozomi-lang/nozomi/main/install.sh | sh
```

Or with Homebrew (once `nozomi-lang/homebrew-tap` is set up):

```sh
brew install nozomi-lang/tap/nozomi
```

`nozomi build` (and `nozomi run` for `async`, `par for`, and Rust crates) still
needs `rustc` on `PATH`, because it compiles Nozomi through Rust. Any version from
1.85 on works, and SIMD types and Rust crates need 1.95 or newer.

## First Steps

With `nozomi` on your `PATH`:

```sh
nozomi new shop
cd shop
nozomi run      # runs src/main.nz
nozomi test     # runs its tests
nozomi build    # makes target/release/shop
```

A project is a folder with a `package.toml`. In one, `run`, `build` and `check`
take `src/main.nz`, and `lint` and `fmt` take all of its files. A module is a
file next to `main.nz`, named with `mod`. A single file needs no project:
`nozomi run file.nz`.

## Try It

| Command | What it does |
| --- | --- |
| `nozomi new name` | Starts a project in a new folder, with `git init` |
| `nozomi init` | Makes a project of this folder, and overwrites nothing |
| `nozomi run file.nz` | Checks and runs a program. It compiles only what the interpreter can't run, such as Rust crates, `async` and `par for` |
| `nozomi run --check-unsafe file.nz` | Runs a program slowly, and stops at the first wrong use of memory |
| `nozomi build file.nz` | Makes a native program |
| `nozomi check file.nz` | Reports every error and warning, without running anything |
| `nozomi lint file.nz` | The same, but a warning fails too, for CI. `--pedantic` adds stricter ones |
| `nozomi fix file.nz` | Makes the fixes that need no decision, for errors and warnings |
| `nozomi explain code` | Explains an error or a warning, such as `use-after-move`. `--last` takes the last one |
| `nozomi guide` | Teaches Nozomi to an AI. It is also a [skill](skills/nozomi/SKILL.md) |
| `nozomi types file.nz` | Shows the file with every type written out |
| `nozomi interface file.nz` | Shows a draft of a module's `.nzi`, with `_` where the code doesn't say the type |
| `nozomi fmt file.nz` | Formats a file |
| `nozomi lsp` | Runs the language server over stdio (diagnostics, hover, go-to-definition, formatting, quick-fixes) |
| `nozomi test` | Runs the functions with `#[test]` above them, and the examples in doc comments |
| `nozomi bench` | Times the programs in `benches`, against the last run and against the best Rust and C++ libraries, and shows their memory |

More programs are in [`examples/`](examples).

### Editor Support

`nozomi lsp` speaks the Language Server Protocol over stdin and stdout. Any
editor with a generic LSP client can connect to it for `.nz` and `.nzi` files
by launching `nozomi lsp`:

- **Neovim (`nvim-lspconfig` / `vim.lsp.config`)**: set `cmd = { "nozomi", "lsp" }` and `filetypes = { "nozomi" }`.
- **Helix (`languages.toml`)**: configure a language server with `command = "nozomi"` and `args = ["lsp"]`.
- **VS Code / Zed**: point a generic LSP client (or the upcoming editor extension) at `nozomi lsp` over stdio.

## What Doesn't Work Yet

- **Rust crates**: macros, the attributes of a derive, async functions, and functions whose types
  use what Rust's own traits say, such as `IntoIterator`'s `IntoIter`.
- **Nozomi libraries.** There is no package manager for them.
- **C interop** is designed, but not built.
- **`Net`** has TCP, but no TLS or HTTP yet, and has never run on Linux.
- **Editors** have no Nozomi plugin yet.

## Inside the Repo

| Folder | What it holds |
| --- | --- |
| `crates/nozomi_syntax` | Tokens, indentation, the parser and the formatter |
| `crates/nozomi_compiler` | The type checker, interpreter and Rust backend |
| `crates/nozomi` | The `nozomi` command |
| `std` | The standard library: `.nz` is the code, `.nzi` its public types and docs |
| `benches` | Programs that measure speed. `benches/rivals` has them with the best Rust and C++ libraries, and `benches/ai/run.py` measures how well an AI writes Nozomi |
| `tests` | Nozomi programs with the output or errors they must give |

`cargo test` runs every test.

## Licence

[Apache 2.0 with the LLVM exception](LICENSE). Programs you build with Nozomi
are yours: you don't have to mention Nozomi or ship its licence with them.
