//! `nozomi build` on the same programs the interpreter runs: a native
//! program must print exactly what the interpreter does (D244). And the
//! programs in `tests/ownership-errors/`, which the interpreter accepts,
//! must fail to build with the errors in `x.expect`, one
//! `line: error[code]: message` per line.
//!
//! These need `rustc`. Builds aren't optimized here, to keep them fast.

use nozomi_compiler::build::{build, BuildError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Run `check` on every `.nz` file in a folder, a few at a time.
fn each_program(folder: &str, check: impl Fn(&Path, &Path) -> Result<(), String> + Sync) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(root().join(folder))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nz"))
        .collect();
    if folder == "tests/programs" {
        // A program in several files is a folder with a `main.nz`.
        paths.extend(
            std::fs::read_dir(root().join("tests/modules"))
                .unwrap()
                .map(|e| e.unwrap().path().join("main.nz"))
                .filter(|p| p.exists()),
        );
    }
    paths.sort();
    assert!(!paths.is_empty());
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(p) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = if p.ends_with("main.nz") { p.parent().unwrap() } else { p.as_path() }
                        .file_stem()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned();
                    let work = std::env::temp_dir().join(format!(
                        "nozomi-test-{}-{}-{name}",
                        std::process::id(),
                        folder.replace('/', "-")
                    ));
                    let result = check(p, &work);
                    let _ = std::fs::remove_dir_all(&work);
                    if let Err(e) = result {
                        failures.lock().unwrap().push(format!("== {name}\n{e}"));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(failures.is_empty(), "{} of {} programs failed:\n{}", failures.len(), paths.len(), failures.join("\n"));
}

fn show(e: BuildError) -> String {
    match e {
        BuildError::Tool(m) => m,
        BuildError::Program(errors, sources) => {
            let lines: Vec<String> = errors
                .iter()
                .map(|e| {
                    let (_, text, at) = sources.locate(&e.span);
                    format!("{}: error[{}]: {}", nozomi_compiler::line_col(text, at.start).0, e.code, e.message)
                })
                .collect();
            lines.join("\n")
        }
    }
}

/// Build a program and compare what it prints with its `.out` or `.err`.
fn prints_what_it_should(path: &Path, work: &Path) -> Result<(), String> {
    let source = std::fs::read_to_string(path).unwrap();
    let program = work.join("program");
    build(&path.to_string_lossy(), &source, work, &program, false).map_err(show)?;
    let args = std::fs::read_to_string(path.with_extension("args")).unwrap_or_default();
    let out =
        Command::new(&program).args(args.split_whitespace()).current_dir(root()).output().map_err(|e| e.to_string())?;
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if let Ok(expected) = std::fs::read_to_string(path.with_extension("err")) {
        let got = stderr.lines().next().unwrap_or("").trim_start_matches("error: ");
        return if got == expected.trim() && out.status.code() == Some(1) {
            Ok(())
        } else {
            Err(format!("expected the error\n  {}\ngot\n  {stderr}", expected.trim()))
        };
    }
    let expected = std::fs::read_to_string(path.with_extension("out")).unwrap_or_default();
    if stdout == expected && out.status.success() {
        Ok(())
    } else {
        Err(format!("--- expected\n{expected}--- got ({})\n{stdout}{stderr}", out.status))
    }
}

#[test]
fn native_programs_print_what_the_interpreter_does() {
    each_program("tests/programs", prints_what_it_should);
}

/// The README's programs.
#[test]
fn the_examples_work() {
    each_program("examples", prints_what_it_should);
}

/// What `nozomi run` can't do yet.
#[test]
fn programs_only_the_backend_runs() {
    each_program("tests/native", prints_what_it_should);
}

/// `Vector` is `std/core/vector.nz`, never Rust's `Vec`.
#[test]
fn programs_have_their_own_vector() {
    let mut found = Vec::new();
    for folder in ["tests/programs", "tests/native", "examples"] {
        for entry in std::fs::read_dir(root().join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "nz") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let rust = nozomi_compiler::build::to_rust(&path.to_string_lossy(), &source)
                .unwrap_or_else(|e| panic!("{}: {}", path.display(), show(e)))
                .source;
            let program = rust.split("mod nz {").next().unwrap();
            found.extend(
                program
                    .lines()
                    .filter(|l| l.contains("Vec<") || l.contains("Vec::") || l.contains("vec!["))
                    .map(|l| format!("{}: {l}", path.display())),
            );
        }
    }
    assert!(found.is_empty(), "{} lines use Rust's Vec, such as\n{}", found.len(), found[0]);
}

#[test]
fn ownership_mistakes_get_the_right_errors() {
    each_program("tests/ownership-errors", |path, work| {
        let source = std::fs::read_to_string(path).unwrap();
        let got = match build(&path.to_string_lossy(), &source, work, &work.join("program"), false) {
            Ok(()) => "no error".to_string(),
            Err(e) => show(e),
        };
        let expected = std::fs::read_to_string(path.with_extension("expect")).unwrap_or_default();
        if got == expected.trim() {
            Ok(())
        } else {
            Err(format!("--- expected\n{}\n--- got\n{got}", expected.trim()))
        }
    });
}
