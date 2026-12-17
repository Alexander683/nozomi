//! The program corpus in `tests/programs/`: every `x.nz` runs in the
//! interpreter and its output must equal `x.out`, or, for a program that
//! must fail, its error message must equal `x.err`. `x.args` holds the
//! command line. Every later stage (checker, Cranelift, LLVM) must pass
//! the same corpus (D244). Every program must type-check first.

use nozomi_compiler::check::check_file_facts;
use nozomi_compiler::eval::{run_checked, Output};
use nozomi_compiler::parse::parse_file;

fn run_program(path: &std::path::Path) -> Result<(), String> {
    let source = std::fs::read_to_string(path).unwrap();
    let (file, errors) = parse_file(&source);
    if !errors.is_empty() {
        return Err(format!("parse errors: {errors:?}"));
    }
    let (type_errors, facts) = check_file_facts(&file);
    if !type_errors.is_empty() {
        let lines: Vec<String> = type_errors.iter().map(|e| format!("  error[{}] at byte {}: {}", e.code, e.span.start, e.message)).collect();
        return Err(format!("type errors:\n{}", lines.join("\n")));
    }
    let args: Vec<String> = std::fs::read_to_string(path.with_extension("args"))
        .map(|s| s.split_whitespace().map(String::from).collect())
        .unwrap_or_default();
    // Paths in `.args` are relative to the workspace root.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = args
        .into_iter()
        .map(|a| if root.join(&a).exists() { root.join(&a).to_string_lossy().into_owned() } else { a })
        .collect();
    // Deep recursion needs a large stack, as `nozomi run` gives it.
    let (result, out) = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn_scoped(s, || run_checked(&file, args, Output::Capture(String::new()), facts))
            .unwrap()
            .join()
            .unwrap()
    });
    let Output::Capture(out) = out else { unreachable!() };
    match (result, std::fs::read_to_string(path.with_extension("err"))) {
        (Err(e), Ok(expected)) => {
            if e.msg.trim() == expected.trim() {
                Ok(())
            } else {
                Err(format!("expected the error\n  {}\ngot\n  {}", expected.trim(), e.msg))
            }
        }
        (Err(e), Err(_)) => Err(format!("run-time error: {} at byte {}\noutput so far:\n{out}", e.msg, e.span.start)),
        (Ok(_), Ok(expected)) => Err(format!("expected the error `{}`, but the program finished:\n{out}", expected.trim())),
        (Ok(_), Err(_)) => {
            let expected = std::fs::read_to_string(path.with_extension("out")).unwrap_or_default();
            if out == expected {
                Ok(())
            } else {
                Err(format!("--- expected\n{expected}--- got\n{out}"))
            }
        }
    }
}

#[test]
fn programs_run_and_print_what_they_should() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/programs");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nz"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for p in &paths {
        if let Err(msg) = run_program(p) {
            failures.push(format!("== {}\n{msg}", p.file_name().unwrap().to_string_lossy()));
        }
    }
    assert!(failures.is_empty(), "{} of {} programs failed:\n{}", failures.len(), paths.len(), failures.join("\n"));
}
