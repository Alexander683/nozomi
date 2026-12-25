# Using Rust Crates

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
the rest of the program.

## Traits

A Rust trait brings its methods to Nozomi's own types: after
`use Rust.rand.seq.SliceRandom`, a Vector can `cards.shuffle &mut rng`.

## Derives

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

## Rust's Own Library

Rust's own library is there too, without a `package.toml`. Nozomi reads it from
its source, which `rustup component add rust-src` installs, and which the Rust that
Nozomi downloads has:

```nozomi
use Rust.std.thread.spawn

let main () =
  let names = ["ada", "bob"]
  let count = spawn move fun () -> names.len
  print "#{count.join |> .unwrap}"
```

## What Is Missing

- Macros.
- The attributes of a derive, such as `#[serde(…)]`.
- Async functions, so async crates such as `tokio` don't work.
- A Map given directly to a generic function.
- Functions whose types use what Rust's own traits say, such as `IntoIterator`'s
  `IntoIter`.
