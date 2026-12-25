//! `nozomi check --json`, `nozomi fix` and `nozomi explain`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn nozomi(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nozomi")).args(args).output().expect("run nozomi");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (out.status.success(), text(&out.stdout), text(&out.stderr))
}

/// A file with this text, outside the repository.
fn file(name: &str, text: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nozomi-fixes-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("main.nz");
    std::fs::write(&path, text).unwrap();
    path
}

const BROKEN: &str = "\
let grow (names: &mut Vector<String>) = names.push \"z\"

let last (names: &Vector<String>) =
  return names.len

let main () =
  let names = [\"ann\"]
  grow names
  let other = names
  print \"#{names.len}   #{last other}\"
";

#[test]
fn json_has_a_line_for_each_error() {
    let path = file("json", "let main () =\n  let a = \"é\"\n  let b = a\n  print \"#{a} #{b}\"\n");
    let (is_good, out, _) = nozomi(&["check", "--json", path.to_str().unwrap()]);
    assert!(!is_good);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 1, "{out}");
    for part in [
        r#"{"code":"use-after-move","message":"`a` was moved, so it can't be used here","#,
        r#""line":4,"column":12,"end_line":4,"end_column":13,"#,
        r#""notes":[{"message":"it was moved here","#,
        r#""fix":{"applies":"maybe","edits":[{"#,
        r#""new":"a.clone"}]}}"#,
    ] {
        assert!(lines[0].contains(part), "no {part}:\n{out}");
    }
}

/// `{ a.clone }` isn't a field.
#[test]
fn a_copy_in_a_short_field_names_the_field() {
    let program = |body: &str| format!("struct Both\n  a: String\n  b: String\n\nlet main () =\n{body}\n");
    for (body, new) in [
        ("  let xs = [\"x\"]\n  for a in xs\n    let both = Both { a, b: \"y\" }\n    print both.b", ": a.clone"),
        ("  let b = \"x\"\n  let c = b\n  print \"#{Both { a: c, b }.a}\"", "b.clone"),
        ("  let (a, b) = (\"x\", \"y\")\n  let both = Both { a, b }\n  print \"#{b} #{both.a}\"", "b: b.clone"),
        ("  let xs = [\"x\"]\n  for a in xs\n    let both = Both { a: a, b: \"y\" }\n    print both.b", ".clone"),
    ] {
        let path = file("short", &program(body));
        let (_, out, _) = nozomi(&["check", "--json", path.to_str().unwrap()]);
        assert!(out.contains(&format!("\"new\":\"{new}\"")), "no {new}:\n{out}");
    }
}

#[test]
fn fix_makes_the_edits_that_need_no_decision() {
    let path = file("fix", BROKEN);
    let (is_good, out, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert_eq!(out.lines().count(), 3, "{out}");
    let expected = BROKEN
        .replace("return names.len", "names.len")
        .replace("let names = [", "let mut names = [")
        .replace("grow names\n", "grow &mut names\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
    // Whether to copy `names` is for a person.
    assert!(!is_good && err.contains("error[use-after-move]") && err.contains("1 error"), "{err}");
}

/// `if` without `then`, commas between the values of a variant, `while let`.
#[test]
fn fix_translates_habits_from_other_languages() {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors/");
    let source = std::fs::read_to_string(format!("{tests}other_languages.nz")).unwrap();
    let path = file("habits", &source);
    let (is_good, out, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(is_good, "{err}");
    assert_eq!(out.lines().count(), 21, "{out}");
    let (_, out, err) = nozomi(&["run", path.to_str().unwrap()]);
    assert_eq!(out, "1\n2\n3\n2 0.0\n31.0\n1.0 1\n", "{err}");
}

#[test]
fn fix_indents_arms_and_adds_ok() {
    let text = "\
let sign (n: i32) : Result<String, String> =
  if n < 0 then
    fail \"negative\"
  else if n == 0 then
    \"zero\"
  else
    match n with
    | 1 -> \"one\"
    | _ ->
      let text = \"many\"
      text.upper

let half (n: u32) =
  fail \"#{n} is odd\" if n % 2 == 1
  n / 2

print \"#{sign 0:?} #{sign 1:?} #{sign 2:?} #{half 4:?}\"
";
    let path = file("ok", text);
    let (is_good, _, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(is_good, "{err}");
    let expected = "\
let sign (n: i32) : Result<String, String> =
  if n < 0 then
    fail \"negative\"
  else if n == 0 then
    Ok \"zero\"
  else
    match n with
      | 1 -> Ok \"one\"
      | _ ->
        let text = \"many\"
        Ok text.upper

let half (n: u32) =
  fail \"#{n} is odd\" if n % 2 == 1
  Ok (n / 2)

print \"#{sign 0:?} #{sign 1:?} #{sign 2:?} #{half 4:?}\"
";
    assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
}

/// `load("a").await`
#[test]
fn fix_puts_await_first() {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors/");
    let path = file("await", &std::fs::read_to_string(format!("{tests}async_habits.nz")).unwrap());
    let (is_good, _, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(is_good, "{err}");
    let expected = "\
let async load name =
  _ = await Time.sleep (millis 1)
  \"#{name}!\"

let text = await load \"x\"
print (await load \"y\")
print (await load \"z\").upper
let later = load text
print (await later)
";
    assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn an_unknown_method_gives_a_hint() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors/unknown_methods.nz");
    let (_, _, err) = nozomi(&["check", path]);
    let hints: Vec<&str> = err.lines().filter_map(|l| l.trim().strip_prefix("= help: ")).collect();
    let expected = [
        "it is called `len`",
        "it is called `upper`",
        "write `\"#{x}\"`, which makes text of any value",
        "did you mean `greeting`?",
        "did you mean `name`?",
        "write `m.get k`, which returns an Option (D267)",
        "it is called `contains_key`",
        "`nozomi guide SortedMap` shows what it has",
        "`Io.read_all.lines` has every line, and `Io.read_line` reads the next one",
    ];
    assert_eq!(hints, expected, "{err}");
}

#[test]
fn fix_keeps_both_parentheses() {
    let source = "let main () =\n  let c: u32 = [1, 2].fold 0 (move (+))\n  print c\n";
    let path = file("parentheses", source);
    let (is_good, _, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(is_good, "{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source.replace("move ", ""));
}

#[test]
fn fix_leaves_a_file_with_uncommitted_changes() {
    let path = file("dirty", BROKEN);
    let folder = path.parent().unwrap();
    assert!(Command::new("git").args(["init", "-q"]).current_dir(folder).status().unwrap().success());
    let (is_good, _, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(!is_good && err.contains("--allow-dirty"), "{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), BROKEN);
}

/// The codes that need several files, a Rust crate, Miri or a mistake in the
/// compiler, so their pages have no program that `check` can try.
const WITHOUT_EXAMPLE: [&str; 12] = [
    "backend",
    "interface-mismatch",
    "memory-leak",
    "missing-module",
    "no-main",
    "non-canonical",
    "private",
    "rust-crate",
    "statement-in-module",
    "undefined-behaviour",
    "unsupported",
    "unused-use",
];

/// The first program on a page has its error, and the second has none.
#[test]
fn the_examples_on_the_pages_are_true() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("explain");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let code = path.file_stem().unwrap().to_str().unwrap();
        let (is_good, page, _) = nozomi(&["explain", code]);
        assert!(is_good, "`nozomi explain {code}` doesn't know its page");
        if WITHOUT_EXAMPLE.contains(&code) {
            continue;
        }
        let examples: Vec<&str> =
            page.split("```nozomi\n").skip(1).map(|e| e.split_once("```").expect("the end").0).collect();
        assert!(!examples.is_empty(), "{code} has no example");
        for (i, example) in examples.iter().enumerate() {
            let program = file(code, example);
            let (_, _, err) = nozomi(&["lint", "--pedantic", "--canonical", program.to_str().unwrap()]);
            let errors: Vec<&str> =
                err.lines().filter(|l| l.starts_with("error[") || l.starts_with("warning[")).collect();
            let is_right =
                if i == 0 { errors.iter().all(|e| e.contains(code)) && !errors.is_empty() } else { err.is_empty() };
            assert!(is_right, "example {i} of {code}:\n{err}");
        }
    }
}

/// Every error that a test expects has a page.
#[test]
fn every_error_has_a_page() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let (_, pages, _) = nozomi(&["explain"]);
    for folder in ["type-errors", "ownership-errors", "module-errors", "rust-crates", "unsafe-errors"] {
        let mut left = vec![tests.join(folder)];
        while let Some(path) = left.pop() {
            if path.is_dir() {
                left.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            } else if path.extension().is_some_and(|e| e == "expect") {
                for part in std::fs::read_to_string(&path).unwrap().split("error[").skip(1) {
                    let code = part.split(']').next().unwrap();
                    assert!(pages.lines().any(|l| l.trim() == code), "`{code}` has no page");
                }
            }
        }
    }
}

#[test]
fn explain_last_shows_the_users_own_code() {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("explain-last");
    std::fs::create_dir_all(&home).unwrap();
    let run = |args: &[&str]| {
        let mut nozomi = Command::new(env!("CARGO_BIN_EXE_nozomi"));
        for var in ["HOME", "XDG_CACHE_HOME", "LOCALAPPDATA"] {
            nozomi.env(var, &home);
        }
        String::from_utf8(nozomi.args(args).output().unwrap().stdout).unwrap()
    };
    run(&["check", concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors/nonex.nz")]);
    let page = run(&["explain", "--last"]);
    assert!(page.starts_with("error[non-exhaustive]"), "{page}");
    assert!(page.contains("7 |   match s with") && page.contains("\n# non-exhaustive\n"), "{page}");
}

/// D423: the fix adds a `use` for each specialized collection, below the
/// comment that heads the file and before the `use` lines it has.
#[test]
fn fix_adds_each_missing_use() {
    let body = "\
let main () =
  let mut heap: Heap<u32> = Heap.new
  heap.push 1
  let queue: Deque<u32> = Deque.new
  let list: List<u32> = List.new
  let block: Block<u32> = Block.new 1
  let map: SortedMap<u32, u32> = SortedMap.new
  print \"#{heap.len} #{queue.len} #{list.len} #{block.len} #{map.len}\"
";
    for had in ["//! Counts.\n\n", "//! Counts.\n\nuse Nozomi.Heap\n\n"] {
        let path = file("missing-use", &format!("{had}{body}"));
        let (is_good, _, err) = nozomi(&["fix", path.to_str().unwrap()]);
        assert!(is_good, "{err}");
        let fixed = std::fs::read_to_string(&path).unwrap();
        assert!(fixed.starts_with("//! Counts.\n\nuse Nozomi."), "{fixed}");
        for name in ["Heap", "Deque", "List", "Block", "SortedMap"] {
            assert_eq!(fixed.matches(&format!("use Nozomi.{name}\n")).count(), 1, "{fixed}");
        }
        let (is_good, _, err) = nozomi(&["check", path.to_str().unwrap()]);
        assert!(is_good, "{err}");
    }
}

/// A module is checked as part of its program, and each is fixed on its own,
/// though the other still lacks its `use`.
#[test]
fn fix_adds_a_use_to_a_module() {
    let main = "mod UseOne\nmod UseTwo\n\nlet main () = print \"#{UseOne.count} #{UseTwo.count}\"\n";
    let main_path = file("use-modules", main);
    let folder = main_path.parent().unwrap();
    let module = |name: &str, ty: &str| {
        let path = folder.join(name);
        let text = format!("/// Counts.\nlet count () : usize =\n  let q: {ty}<u32> = {ty}.new\n  q.len\n");
        std::fs::write(&path, text).unwrap();
        path
    };
    let modules = [(module("use_one.nz", "Deque"), "Deque"), (module("use_two.nz", "List"), "List")];
    for (path, ty) in &modules {
        let (_, out, err) = nozomi(&["fix", path.to_str().unwrap(), "--allow-dirty"]);
        assert_eq!(out.lines().count(), 1, "{out}{err}");
        let fixed = std::fs::read_to_string(path).unwrap();
        assert!(fixed.starts_with(&format!("use Nozomi.{ty}\n\n/// Counts.\n")), "{fixed}");
    }
    let (is_good, _, err) = nozomi(&["check", main_path.to_str().unwrap()]);
    assert!(is_good, "{err}");
}

/// `next` skipped a round before D420.
#[test]
fn fix_writes_continue_for_next_only_where_it_is_certain() {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors/");
    let source = std::fs::read_to_string(format!("{tests}old-next.nz")).unwrap();
    let path = file("next", &source);
    let (_, out, err) = nozomi(&["fix", path.to_str().unwrap()]);
    assert_eq!(out.lines().count(), 6, "{out}{err}");
    let fixed = std::fs::read_to_string(&path).unwrap();
    assert_eq!(fixed.matches("continue").count(), 7, "{fixed}");
    assert!(fixed.contains("for n in 0..next\n    next if n == 1\n"), "{fixed}");
    assert!(fixed.contains("  next if done\n"), "{fixed}");

    // Where `next` names something, or could be a value, nothing is changed.
    let kept = "let main () =\n  for n in 0..3\n    let x: u32 = next + n\n    print x\n";
    let path = file("operand", kept);
    let (is_good, _, _) = nozomi(&["fix", path.to_str().unwrap()]);
    assert!(!is_good);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), kept);
}
