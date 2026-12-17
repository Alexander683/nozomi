//! The type-error corpus in `tests/type-errors/`: every `x.nz` must fail
//! to type-check with exactly the errors in `x.expect`, one
//! `error[code]: message` per line, in source order.

use nozomi_compiler::check::check_file;
use nozomi_compiler::parse::parse_file;

#[test]
fn bad_programs_get_the_right_errors() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/type-errors");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nz"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for p in &paths {
        let source = std::fs::read_to_string(p).unwrap();
        let (file, parse_errors) = parse_file(&source);
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if !parse_errors.is_empty() {
            failures.push(format!("== {name}: parse errors: {parse_errors:?}"));
            continue;
        }
        let got: Vec<String> = check_file(&file).iter().map(|e| format!("error[{}]: {}", e.code, e.message)).collect();
        let expected: Vec<String> = std::fs::read_to_string(p.with_extension("expect"))
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(String::from)
            .collect();
        if got != expected {
            failures.push(format!("== {name}\n--- expected\n{}\n--- got\n{}", expected.join("\n"), got.join("\n")));
        }
    }
    assert!(failures.is_empty(), "{} of {} files failed:\n{}", failures.len(), paths.len(), failures.join("\n"));
}
