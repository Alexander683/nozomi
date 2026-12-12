//! `azra check <file.az>` — parse a file and report every parse error as
//! `file:line:column: error: message`, exiting 1 if there were errors.
//!
//! A diagnostic is a declared data structure with an owner ("## Diagnostics"
//! in `toolchain.md`), but no type errors exist yet, so M0 only prints what
//! the parser reports.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `azra check <file.az>`; a bare `<file.az>` also works for now.
    let path: &str = match args.len() {
        2 if args[0] == "check" => &args[1],
        1 => &args[0],
        _ => {
            eprintln!("usage: azra check <file.az>");
            return ExitCode::FAILURE;
        }
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{path}: {err}");
            return ExitCode::FAILURE;
        }
    };
    check(path, &source)
}

/// Parse `source` and print one diagnostic line per parse error.
fn check(path: &str, source: &str) -> ExitCode {
    let parsed = azra_syntax::parse(source);
    let mut errors = parsed.errors.clone();
    // Report errors in source order, whatever order the recovery found them.
    errors.sort_by_key(|err| err.range.start);
    for err in &errors {
        let (line, column) = line_and_column(source, err.range.start);
        println!("{path}:{line}:{column}: error: {}", err.message);
    }
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Turn a byte offset into a 1-based line and 1-based column (by characters,
/// not bytes).
fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for (i, ch) in source.char_indices() {
        if i >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}